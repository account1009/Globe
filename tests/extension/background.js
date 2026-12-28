// Everything is told to the server of the page that is open, which prints it.
let count = 0;
async function say(text) {
    const [tab] = await browser.tabs.query({ active: true, currentWindow: true });
    await fetch(new URL("/log?" + encodeURIComponent("extension " + text), tab.url));
}
browser.browserAction.setBadgeBackgroundColor({ color: "#c01c28" });
browser.browserAction.setBadgeText({ text: "0" });
browser.commands.onCommand.addListener(name => {
    if (name === "windows")
        return windows();
    browser.browserAction.setBadgeText({ text: String(++count) });
    say(name + " " + count);
});
browser.menus.create({ id: "one", title: "First_Item", contexts: ["page"] });
browser.menus.create({ id: "checked", title: "Checked", type: "checkbox", checked: true, contexts: ["page"] });
browser.menus.create({ id: "more", title: "More", contexts: ["page"] });
browser.menus.create({ id: "inner", parentId: "more", title: "Inner", contexts: ["page"] });
browser.menus.create({ id: "button", title: "For the Button", contexts: ["browser_action"] });
browser.menus.onClicked.addListener(info => say("menu " + info.menuItemId));

browser.permissions.onAdded.addListener(added => say("allowed " + added.permissions));

// Runs the steps for tabs and windows, and answers with what came of them.
async function windows() {
    const shape = async () => (await browser.windows.getAll({ populate: true })).map(window =>
        window.state[0] + (window.focused ? "*" : "") + "[" + window.tabs.map(tab => new URL(tab.url).pathname.replace(/^\/|\.html$/g, "") + (tab.active ? "*" : "") + (tab.pinned ? "^" : "")).join(" ") + "]").join(" ");
    const step = async (name, run) => {
        try {
            await run();
            await new Promise(done => setTimeout(done, 700));
            await fetch(base + "/log?" + encodeURIComponent(name + ": " + await shape()));
        } catch (error) {
            await fetch(base + "/log?" + encodeURIComponent(name + ": " + error.message));
        }
    };
    const [first] = await browser.tabs.query({ active: true, currentWindow: true });
    const base = new URL(first.url).origin;
    let second, opened;
    await step("start", async () => {});
    await step("create", async () => { second = await browser.tabs.create({ url: base + "/second.html", active: false }); });
    await step("move", () => browser.tabs.move(second.id, { index: 0 }));
    await step("activate", () => browser.tabs.update(second.id, { active: true }));
    await step("pin", () => browser.tabs.update(first.id, { pinned: true }));
    await step("unpin", () => browser.tabs.update(first.id, { pinned: false }));
    await step("window", async () => { opened = await browser.windows.create({ url: base + "/select.html", width: 700, height: 500 }); });
    await step("move over", () => browser.tabs.move(second.id, { windowId: opened.id, index: -1 }));
    await step("maximize", () => browser.windows.update(opened.id, { state: "maximized" }));
    await step("normal", () => browser.windows.update(opened.id, { state: "normal" }));
    await step("tear off", () => browser.windows.create({ tabId: second.id }));
    await step("remove", () => browser.windows.remove(opened.id));
    await step("close", () => browser.tabs.remove(second.id));
}
