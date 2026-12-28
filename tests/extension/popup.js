const on = (id, run) => document.getElementById(id).addEventListener("click", run);
const show = text => { document.getElementById("result").textContent = text; };
on("alert", () => { alert("From the popup"); show("answered"); });
on("permission", () => browser.permissions.request({ permissions: ["history"] }).then(given => show("history " + given)));
on("grow", () => { document.body.style.height = "480px"; });
on("options", () => browser.runtime.openOptionsPage());
on("close", () => window.close());
