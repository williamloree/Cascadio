import { useCallback, useEffect, useState, type RefObject } from "react";
import { DEMO, call, useLive } from "./api";
import { splitName } from "./graph";

type Device = { id: string; name: string; mic: boolean; on: boolean };

const SAMPLE: Device[] = [
  { id: "a", name: "Haut-parleurs (Logitech PRO X Wireless Gaming Headset)", mic: false, on: true },
  { id: "b", name: "HP 25mx (NVIDIA High Definition Audio)", mic: false, on: false },
  { id: "c", name: "Microphone (Logitech PRO X Wireless Gaming Headset)", mic: true, on: true },
];

/** Switches Windows' own outputs and microphones on and off. */
export function DevicesDialog({ ref }: { ref: RefObject<HTMLDialogElement | null> }) {
  const [devices, setDevices] = useState<Device[]>(DEMO ? SAMPLE : []);
  const [problem, setProblem] = useState("");
  const read = useCallback(() => {
    if (!DEMO) void call<Device[]>("list_devices").then(setDevices, (e) => setProblem(String(e)));
  }, []);
  // Plugged, unplugged, or changed in Windows.
  const present = useLive((s) => [...s.outputs, ...s.mics].map((d) => d.id).join());
  useEffect(read, [read, present]);
  const change = (d: Device, on: boolean) => {
    setProblem("");
    setDevices((all) => all.map((x) => (x.id === d.id ? { ...x, on } : x)));
    call("switch_device", { id: d.id, on }).catch((e) => setProblem(String(e))).finally(read);
  };
  const list = (title: string, mic: boolean) => (
    <fieldset>
      <legend className="mb-1 text-coal2">{title}</legend>
      {devices.filter((d) => d.mic === mic).map((d) => {
        const [name, detail] = splitName(d.name);
        return (
          <label key={d.id} className="flex cursor-pointer items-center gap-3 rounded-md px-2 py-1.5 hover:bg-enamel2">
            <input type="checkbox" checked={d.on} onChange={(e) => change(d, e.target.checked)} className="size-4 shrink-0 accent-coal" />
            <span className={`min-w-0 ${d.on ? "" : "opacity-60"}`}>{name}{detail && <span className="block truncate text-xs text-coal2">{detail}</span>}</span>
          </label>
        );
      })}
    </fieldset>
  );
  return (
    <dialog ref={ref} aria-labelledby="devices-title"
      className="m-auto max-h-[85vh] w-[30rem] space-y-4 overflow-y-auto rounded-xl bg-enamel p-6 text-coal backdrop:bg-black/60">
      <h2 id="devices-title" className="text-xl">Appareils audio</h2>
      <p>Un appareil décoché est désactivé dans Windows : il disparaît de toutes les applications. Recoche-le ici pour le retrouver.</p>
      {list("Sorties", false)}
      {list("Micros", true)}
      {problem && <p role="alert" className="rounded-md bg-amber px-3 py-2">{problem}</p>}
      <div className="flex justify-end"><button onClick={() => ref.current?.close()} className="button main">Fermer</button></div>
    </dialog>
  );
}
