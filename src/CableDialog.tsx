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
      className="m-auto w-[30rem] space-y-4 rounded-xl bg-enamel p-6 text-coal backdrop:bg-black/60">
      <h2 id="cable-title" className="text-xl">Créer la sortie stream</h2>
      {step === "done" ? (
        <p>C'est installé. Si « Stream » n'apparaît pas dans les sorties, redémarre Windows.
          Dans OBS, ajoute une source « Capture audio (entrée) » et choisis « CABLE Output ».</p>
      ) : (
        <>
          <p>Windows a besoin d'un pilote pour créer une sortie audio. Cascadio télécharge et installe
            VB-CABLE, de VB-Audio Software. Windows te demandera ton accord.</p>
          <p className="text-coal2">VB-CABLE est un « donationware » : gratuit, et tu peux soutenir son auteur
            sur www.vb-cable.com. Un redémarrage peut être nécessaire.</p>
        </>
      )}
      {problem && <p role="alert" className="rounded-md bg-amber px-3 py-2">{problem}</p>}
      <div className="flex justify-end gap-2">
        <button onClick={() => ref.current?.close()} className="button !bg-enamel2 !text-coal">Fermer</button>
        {step !== "done" && (
          <button onClick={install} disabled={step === "busy"} className="button main">
            {step === "busy" ? "Installation…" : "Installer VB-CABLE"}
          </button>
        )}
      </div>
    </dialog>
  );
}
