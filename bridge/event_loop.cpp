// SPDX-License-Identifier: GPL-3.0-or-later
#include "event_loop.h"
#include <AK/HashMap.h>
#include <AK/StdLibExtras.h>
#include <AK/Time.h>
#include <LibCore/Event.h>
#include <LibCore/EventReceiver.h>
#include <LibCore/Notifier.h>
#include <LibCore/ThreadEventQueue.h>
#include <glib-unix.h>
#include <mutex>

namespace {

// Threads other than the main one get a context of their own the first time they need one.
GMainContext* thread_context()
{
    static thread_local struct Holder {
        GMainContext* context { g_main_context_is_owner(g_main_context_default()) || g_main_context_acquire(g_main_context_default())
                ? g_main_context_ref(g_main_context_default())
                : g_main_context_new() };
        ~Holder() { g_main_context_unref(context); }
    } holder;
    return holder.context;
}

struct TimerData {
    WeakPtr<Core::EventReceiver> receiver;
    u64 generation;
    bool reload;
};

struct NotifierData {
    WeakPtr<Core::EventReceiver> notifier;
};

std::mutex s_notifier_lock;
HashMap<Core::Notifier*, GSource*>& notifier_sources()
{
    static auto* sources = new HashMap<Core::Notifier*, GSource*>;
    return *sources;
}

void drop_source(GSource* source)
{
    g_source_destroy(source);
    g_source_unref(source);
}

struct SignalHandler {
    Function<void(int)> callback;
    int number;
    guint source;
};
HashMap<int, SignalHandler*>& signal_handlers()
{
    static auto* handlers = new HashMap<int, SignalHandler*>;
    return *handlers;
}

class GLibEventLoop final : public Core::EventLoopImplementation {
public:
    GLibEventLoop()
        : m_context(g_main_context_ref(thread_context()))
    {
    }
    virtual ~GLibEventLoop() override { g_main_context_unref(m_context); }

    virtual int exec() override
    {
        for (;;) {
            if (auto code = exit_code_if_requested(); code.has_value())
                return *code;
            pump(PumpMode::WaitForEvents);
        }
    }

    virtual size_t pump(PumpMode mode) override
    {
        auto count = m_thread_event_queue.process();
        auto may_block = mode == PumpMode::WaitForEvents && count == 0 && !m_thread_event_queue.has_pending_events();
        g_main_context_iteration(m_context, may_block);
        return count + m_thread_event_queue.process();
    }

    virtual void quit(int code) override
    {
        request_exit(code);
        wake();
    }

    virtual void wake() override
    {
        auto* source = g_idle_source_new();
        g_source_set_priority(source, G_PRIORITY_DEFAULT);
        g_source_set_callback(source, [](gpointer) -> gboolean {
            Core::ThreadEventQueue::current().process();
            return G_SOURCE_REMOVE; }, nullptr, nullptr);
        g_source_attach(source, m_context);
        g_source_unref(source);
        g_main_context_wakeup(m_context);
    }

private:
    GMainContext* m_context;
};

}

NonnullOwnPtr<Core::EventLoopImplementation> GLibEventLoopManager::make_implementation()
{
    return adopt_own(*new GLibEventLoop);
}

intptr_t GLibEventLoopManager::register_timer(Core::EventReceiver& receiver, AK::Duration interval, bool should_reload)
{
    auto milliseconds = max<i64>(0, min<i64>(interval.to_milliseconds(), NumericLimits<i32>::max()));
    auto* source = g_timeout_source_new(static_cast<guint>(milliseconds));
    auto* data = new TimerData { receiver.make_weak_ptr(), receiver.timer_generation(), should_reload };
    g_source_set_callback(source, [](gpointer user_data) -> gboolean {
        auto& timer = *static_cast<TimerData*>(user_data);
        // The receiver may unregister this timer, and so free the data, while it handles the event.
        auto reload = timer.reload;
        if (auto receiver = timer.receiver.strong_ref()) {
            Core::TimerEvent event { timer.generation };
            receiver->dispatch_event(event);
        }
        return reload ? G_SOURCE_CONTINUE : G_SOURCE_REMOVE; }, data, [](gpointer user_data) { delete static_cast<TimerData*>(user_data); });
    g_source_attach(source, thread_context());
    return reinterpret_cast<intptr_t>(source);
}

void GLibEventLoopManager::unregister_timer(intptr_t id)
{
    drop_source(reinterpret_cast<GSource*>(id));
}

void GLibEventLoopManager::register_notifier(Core::Notifier& notifier)
{
    auto condition = notifier.type() == Core::Notifier::Type::Write
        ? static_cast<GIOCondition>(G_IO_OUT | G_IO_ERR | G_IO_HUP)
        : static_cast<GIOCondition>(G_IO_IN | G_IO_ERR | G_IO_HUP);
    auto* source = g_unix_fd_source_new(notifier.fd(), condition);
    GUnixFDSourceFunc callback = [](gint, GIOCondition, gpointer user_data) -> gboolean {
        if (auto notifier = static_cast<NotifierData*>(user_data)->notifier.strong_ref()) {
            Core::NotifierActivationEvent event;
            notifier->dispatch_event(event);
        }
        return G_SOURCE_CONTINUE;
    };
    g_source_set_callback(source, G_SOURCE_FUNC(callback), new NotifierData { notifier.make_weak_ptr() },
        [](gpointer user_data) { delete static_cast<NotifierData*>(user_data); });
    {
        std::lock_guard guard(s_notifier_lock);
        notifier_sources().set(&notifier, source);
    }
    notifier.set_owner_thread(AK::ThreadID::current());
    g_source_attach(source, thread_context());
}

void GLibEventLoopManager::unregister_notifier(Core::Notifier& notifier)
{
    GSource* source = nullptr;
    {
        std::lock_guard guard(s_notifier_lock);
        if (auto taken = notifier_sources().take(&notifier); taken.has_value())
            source = *taken;
    }
    if (source)
        drop_source(source);
}

void GLibEventLoopManager::did_post_event()
{
    auto* source = g_idle_source_new();
    g_source_set_priority(source, G_PRIORITY_DEFAULT);
    g_source_set_callback(source, [](gpointer) -> gboolean {
        Core::ThreadEventQueue::current().process();
        return G_SOURCE_REMOVE; }, nullptr, nullptr);
    g_source_attach(source, thread_context());
    g_source_unref(source);
}

int GLibEventLoopManager::register_signal(int number, Function<void(int)> callback)
{
    // GLib can only watch these. The bridge needs no others.
    if (number != SIGHUP && number != SIGINT && number != SIGTERM && number != SIGUSR1 && number != SIGUSR2 && number != SIGWINCH)
        return 0;
    static int next_id = 1;
    auto id = next_id++;
    auto* handler = new SignalHandler { move(callback), number, 0 };
    handler->source = g_unix_signal_add(number, [](gpointer user_data) -> gboolean {
        auto& handler = *static_cast<SignalHandler*>(user_data);
        handler.callback(handler.number);
        return G_SOURCE_CONTINUE; }, handler);
    signal_handlers().set(id, handler);
    return id;
}

void GLibEventLoopManager::unregister_signal(int id)
{
    if (auto handler = signal_handlers().take(id); handler.has_value()) {
        g_source_remove((*handler)->source);
        delete *handler;
    }
}
