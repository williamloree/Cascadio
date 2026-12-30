# Recherche

| Question | Décision | Preuve ou raison |
| --- | --- | --- |
| Éviter le son en double | `IAudioPolicyConfigFactory`, l'interface du « Mélangeur de volume » | Non documentée, utilisée aussi par EarTrumpet. `tests/live.rs` : ancien casque à 0, nouvelle sortie au même niveau |
| Deuxième sortie | Capture du processus (Process Loopback, Windows 10 2004+) puis lecture WASAPI | `tests/live.rs` : même niveau sur la copie |
| Volume | La capture suit le volume de l'application (25 % donne 25 %) | Mesuré |
| Persistance | Windows retient la sortie par programme | Observé : il faut donc mémoriser et rendre la sortie précédente |
| Applications anciennes (winmm) | Ne changent pas en cours de lecture | Mesuré : message « relance l'application » |
| Horloges différentes | Une image audio sautée ou répétée par bloc | Test unitaire, dérive jusqu'à 0,1 % |
| Sortie OBS | VB-CABLE, archive vérifiée par SHA-256 | Un pilote maison exige un certificat EV et la signature de Microsoft |
