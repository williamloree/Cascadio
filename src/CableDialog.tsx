import { useState, type RefObject } from "react";
import { call } from "./api";

export function CableDialog({ ref }: { ref: RefObject<HTMLDialogElement | null> }) {
  const [step, setStep] = useState<"ask" | "busy" | "done">("ask");
  const [problem, setProblem] = useState<string | null>(null);
  const install = () => {
    setStep("busy");
    setProblem(null);
    call("install_cable").then(() => setStep("done"), (e) => { setProblem(String(e)); setStep("ask"); });
  };
  return (
    <dialog ref={ref} aria-labelledby="cable-title"
      className="m-auto w-[30rem] space-y-4 rounded-2xl bg-panel p-6 text-ink backdrop:bg-black/60">
      <h2 id="cable-title" className="text-lg font-semibold">Créer la sortie stream</h2>
      {step === "done" ? (
        <p>C'est installé. Si « Stream » n'apparaît pas dans les sorties, redémarre Windows.
          Dans OBS, ajoute une source « Capture audio (entrée) » et choisis « CABLE Output ».</p>
      ) : (
        <>
          <p>Windows a besoin d'un pilote pour créer une sortie audio. Aiguillage télécharge et installe
            VB-CABLE, de VB-Audio Software. Windows te demandera ton accord.</p>
          <p className="text-soft">VB-CABLE est un « donationware » : gratuit, et tu peux soutenir son auteur
            sur www.vb-cable.com. Un redémarrage peut être nécessaire.</p>
        </>
      )}
      {problem && <p role="alert" className="text-warn">{problem}</p>}
      <div className="flex justify-end gap-2">
        <button onClick={() => ref.current?.close()} className="rounded-lg px-4 py-2 hover:bg-raised">Fermer</button>
        {step !== "done" && (
          <button onClick={install} disabled={step === "busy"} className="rounded-lg bg-ink px-4 py-2 font-medium text-ground">
            {step === "busy" ? "Installation…" : "Installer VB-CABLE"}
          </button>
        )}
      </div>
    </dialog>
  );
}
