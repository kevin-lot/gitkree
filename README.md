# Gitree

Visualiseur d'historique git **multi-projets**, centré sur les **worktrees**.
Rust + egui/eframe + libgit2 (statique). Cibles : macOS et Linux.

## Lancer

```sh
cargo run                       # ouvre l'appli (projets mémorisés)
cargo run -- ~/dev/mon-repo     # ajoute un dépôt au démarrage
cargo run -- --dump ~/dev/repo  # sans UI : affiche worktrees + graphe en texte
cargo test                      # tests du calcul des lanes
```

On peut aussi glisser un dossier dans la fenêtre. Si c'est un worktree lié,
le dépôt principal est retrouvé automatiquement.

## Ce que fait le squelette

- **Sidebar** : projets → worktrees (principal + liés), avec la branche, un
  indicateur de modifications non commitées (●), l'avance/retard sur le
  principal (`+2/-3`), et les états verrouillé ou introuvable.
- **Graphe** : historique en ordre topologique, lanes dessinées à la main
  (`Painter`), merges en cercle creux, étiquettes de worktrees, branches et tags.
  Liste virtualisée (`show_rows`) : seules les lignes visibles sont dessinées.
- **Fusion des worktrees** : chaque worktree coché a sa colonne colorée à
  gauche du graphe. La barre couvre tous les commits atteignables depuis son
  HEAD, et un point marque le HEAD. « Atténuer hors sélection » grise les
  commits qu'aucun worktree coché ne contient.
- **Détails** : message complet, auteur, parents cliquables, et « Présent
  dans » (les worktrees qui contiennent ce commit).
- **Rafraîchissement auto** : `notify` surveille le dossier `.git` commun
  (refs, HEAD, index, `worktrees/`). Les événements sont regroupés pendant
  300 ms, puis le dépôt est rechargé.
- L'état (projets, sélection) est sauvegardé par eframe.

## Architecture

| Fichier | Rôle |
|---|---|
| `src/git.rs` | Chargement via `git2` : worktrees, refs, revwalk, masque d'appartenance `wt_mask` (bit i = atteignable depuis le worktree i, propagé en un passage grâce à l'ordre topologique) |
| `src/graph.rs` | Calcul des lanes, une fois par chargement, testé |
| `src/worker.rs` | Thread de fond : chargements, watcher `notify`, debounce. Communication par channels |
| `src/graph_view.rs` | Dessin des lignes : bande worktrees, graphe, texte |
| `src/app.rs` | État, panneaux, persistance |

L'UI ne fait **jamais** d'I/O git : elle affiche le dernier snapshot reçu.

## Limites connues / pistes

- Historique limité à 20 000 commits (`MAX_COMMITS` dans `app.rs`). Au-delà,
  il faudrait un chargement progressif.
- La couleur d'une lane dépend de son index et non de la branche. Le layout
  simple ne recentre pas la branche principale à gauche.
- Les modifications de fichiers dans un worktree (sans `git add`) ne
  déclenchent pas de rafraîchissement : utiliser le bouton ⟳ ou surveiller
  aussi les dossiers de travail.
- Max 64 worktrees par dépôt (masque `u64`).
- Le dialogue « Ajouter un dépôt » est bloquant (rfd synchrone).

## Packaging (binaire autonome)

`git2` est compilé avec `vendored-libgit2` et sans https/ssh : pas d'OpenSSL ni
de libgit2 système. Le rendu passe par wgpu (Metal sur macOS, Vulkan/GL sur Linux).

```sh
cargo install cargo-packager --locked
cargo packager --release      # .app/.dmg sur macOS ; .deb/AppImage sur Linux
```

Configuration : `[package.metadata.packager]` dans `Cargo.toml`. Il faut
ajouter des icônes (`icons = [...]`) avant une vraie release. Chaque OS se
package sur lui-même (ou en CI avec une matrice macOS + Linux). Sur macOS, il
faut signer et notariser pour éviter l'avertissement Gatekeeper.

### Dépendances de build

- **Linux (Fedora)** : un compilateur C (`gcc`) pour libgit2. Wayland, X11 et xkbcommon sont chargés dynamiquement au
  lancement, présents sur tout bureau.
- **macOS** : `xcode-select --install`.
