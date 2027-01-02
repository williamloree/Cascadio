// A click on the icon sends the sound of the tab to Cascadio, a second one stops.

const ask = (message) => chrome.runtime.sendMessage({ to: "sound", ...message });

async function badge(tab, state) {
  const [text, color, title] = {
    on: ["ON", "#2f7d4f", "Ce son va dans Cascadio. Clique pour arrêter."],
    waiting: ["…", "#95600f", "Cascadio ne répond pas : lance-le et coche « Recevoir le son des onglets ». Le son reste dans le navigateur."],
    failed: ["!", "#b23b36", "Cet onglet ne peut pas être envoyé."],
    off: ["", "#46586b", "Envoyer cet onglet à Cascadio"],
  }[state];
  // The tab may be closed already.
  await Promise.all([
    chrome.action.setBadgeText({ tabId: tab, text }),
    chrome.action.setBadgeBackgroundColor({ tabId: tab, color }),
    chrome.action.setTitle({ tabId: tab, title }),
  ]).catch(() => {});
}

// Two quick clicks must not open the page twice.
let opening = null;
async function open() {
  if (await chrome.offscreen.hasDocument()) return;
  opening ??= chrome.offscreen.createDocument({
    url: "sound.html", reasons: ["USER_MEDIA"], justification: "Lit le son des onglets choisis et l'envoie à Cascadio.",
  }).finally(() => { opening = null; });
  await opening;
}

chrome.action.onClicked.addListener(async (tab) => {
  try {
    await open();
    if (await ask({ do: "stop", tab: tab.id })) return;
    const stream = await chrome.tabCapture.getMediaStreamId({ targetTabId: tab.id });
    await ask({ do: "start", tab: tab.id, stream, site: new URL(tab.url).host || "fichier" });
  } catch (e) {
    console.warn(e);
    await badge(tab.id, "failed");
  }
});

chrome.runtime.onMessage.addListener((m) => {
  if (m.to === "badge") void badge(m.tab, m.state);
});

// The browser clears the badge when the tab opens another page.
chrome.tabs.onUpdated.addListener(async (tab, change) => {
  if (change.status !== "complete" || !(await chrome.offscreen.hasDocument())) return;
  const state = await ask({ do: "state", tab });
  if (state) await badge(tab, state);
});
