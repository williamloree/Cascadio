// Hidden page that holds the captured tabs. Each has its own connection to Cascadio.

// Same port in `src-tauri/src/tabs.rs`.
const CASCADIO = "ws://127.0.0.1:4700/tab";
const RETRY = 2000;
/** tab -> what stops it, and its state. */
const tabs = new Map();

async function start({ tab, stream, site }) {
  const media = await navigator.mediaDevices.getUserMedia({
    audio: { mandatory: { chromeMediaSource: "tab", chromeMediaSourceId: stream } },
  });
  const audio = new AudioContext({ sampleRate: 48000 });
  let socket = null;
  let timer = 0;
  // Given by Cascadio, asked again when it comes back.
  let name = null;
  const me = { state: "waiting", stop };
  const say = (state) => {
    me.state = state;
    chrome.runtime.sendMessage({ to: "badge", tab, state }).catch(() => {});
  };
  function stop() {
    if (tabs.get(tab) !== me) return;
    tabs.delete(tab);
    clearTimeout(timer);
    socket?.close();
    media.getTracks().forEach((t) => t.stop());
    void audio.close();
    say("off");
  }
  tabs.set(tab, me);
  try {
    await audio.audioWorklet.addModule("packets.js");
  } catch (e) {
    stop();
    throw e;
  }
  // A captured tab is silent in the browser: it is played here while Cascadio does not play it.
  const source = audio.createMediaStreamSource(media);
  const here = audio.createGain();
  source.connect(here).connect(audio.destination);
  const packets = new AudioWorkletNode(audio, "packets", { channelCount: 2, channelCountMode: "explicit" });
  // Its output is silence, but only what reaches the destination runs.
  source.connect(packets).connect(audio.destination);
  const playHere = (yes) => here.gain.setTargetAtTime(yes ? 1 : 0, audio.currentTime, 0.01);
  packets.port.onmessage = (e) => {
    // Late by a second: better a hole than a delay that stays.
    if (socket?.readyState === WebSocket.OPEN && socket.bufferedAmount < 400_000) socket.send(e.data);
  };

  const connect = () => {
    if (tabs.get(tab) !== me) return;
    socket = new WebSocket(CASCADIO);
    socket.onopen = () => { socket.send(JSON.stringify({ site, name })); say("on"); };
    socket.onmessage = (e) => {
      const m = JSON.parse(e.data);
      if (m.name) name = m.name;
      else playHere(!m.heard);
    };
    socket.onclose = () => {
      if (tabs.get(tab) !== me) return;
      playHere(true);
      if (me.state !== "waiting") say("waiting");
      timer = setTimeout(connect, RETRY);
    };
  };
  say("waiting");
  connect();
  media.getAudioTracks()[0].onended = stop;
}

chrome.runtime.onMessage.addListener((m, _, answer) => {
  if (m.to !== "sound") return;
  const known = tabs.get(m.tab);
  if (m.do === "state") answer(known?.state ?? null);
  if (m.do === "stop") { known?.stop(); answer(!!known); }
  if (m.do !== "start") return;
  start(m).then(() => answer(true), (e) => {
    console.warn(e);
    chrome.runtime.sendMessage({ to: "badge", tab: m.tab, state: "failed" }).catch(() => {});
    answer(false);
  });
  return true;
});
