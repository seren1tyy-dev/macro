# Pink Macro

Application Windows en Rust pour répéter deux touches configurables avec une interface sombre rose.

## Utilisation

- Choisir les deux touches à répéter et le raccourci d'activation.
- Choisir **Maintenir** (actif tant que le raccourci est maintenu) ou **Basculer** (activation/désactivation à chaque pression).
- Régler la cadence de **1 à 300 CPS** avec le curseur ou les raccourcis rapides.
- Le CPS correspond au nombre de pressions par seconde pour chacune des deux touches configurées.
- **Insert** affiche ou masque la fenêtre.

Les touches sont injectées au niveau système avec `SendInput` et des scan codes. Utilisez l'outil uniquement dans les applications où l'automatisation est autorisée. La cadence réelle dépend de Windows et de l'application ciblée ; 300 CPS est une consigne maximale, pas une garantie de cadence exacte.

## Capture automatique des touches

Les boutons de capture passent en mode écoute : la prochaine touche physique pressée devient la touche sélectionnée. `Échap` annule la capture. La capture n'utilise pas une liste déroulante de touches prédéfinies.

## Build

Sur Windows : `cargo build --release`.

GitHub Actions compile automatiquement sur `windows-latest` à chaque push et sur demande (Actions → Build Windows → Run workflow). L'exécutable est publié comme artefact `macro-windows-x64`.
