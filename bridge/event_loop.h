// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
#include <LibCore/EventLoopImplementation.h>

// Runs Ladybird's event loop on GLib, so that IPC and timers are served by GTK's main loop.
class GLibEventLoopManager final : public Core::EventLoopManager {
public:
    virtual NonnullOwnPtr<Core::EventLoopImplementation> make_implementation() override;
    virtual intptr_t register_timer(Core::EventReceiver&, AK::Duration interval, bool should_reload) override;
    virtual void unregister_timer(intptr_t) override;
    virtual void register_notifier(Core::Notifier&) override;
    virtual void unregister_notifier(Core::Notifier&) override;
    virtual void did_post_event() override;
    virtual int register_signal(int, Function<void(int)>) override;
    virtual void unregister_signal(int) override;
};
