# Macro

Application Windows en Rust pour répéter deux touches configurables avec une hotkey globale.

## Utilisation

- Choisir les deux touches et la hotkey dans l'interface.
- Choisir **Hold** (actif tant que la hotkey est maintenue) ou **Toggle** (activation/désactivation à chaque pression).
- Régler l'intervalle entre les cycles. La valeur minimale est volontairement bornée à 1 ms.
- **Insert** affiche ou masque la fenêtre.

Les touches sont injectées au niveau système avec `SendInput` et des scan codes. Utilisez l'outil uniquement dans les applications où l'automatisation est autorisée. Certaines applications protégées ou certains jeux peuvent bloquer l'injection.

## Build

Sur Windows : `cargo build --release`.

GitHub Actions compile automatiquement sur `windows-latest` à chaque push et sur demande (Actions → Build Windows → Run workflow). L'exécutable est publié comme artefact `macro-windows-x64`.
