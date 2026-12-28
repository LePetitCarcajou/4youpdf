# Format du manifeste de module

Fichier `manifest.toml` à la racine du module. Parsé et validé par `fyp-host`
**avant** tout chargement de code (`fyp_plugin_api::Manifest::validate`).
Le code est dans `module.wasm`, à côté du manifeste : une commande WASI
compilée pour `wasm32-wasip1` (voir « Exécution » plus bas). La signature
est dans `module.minisig` (voir « Signature »).

```toml
id = "org.fouryoupdf.merge"       # unique, style DNS inversé
name = "Fusionner"                # nom affiché
version = "0.1.0"                 # SemVer du module
api_version = "0.2.0"             # SemVer de fyp-plugin-api ciblée
license = "AGPL-3.0-or-later"     # SPDX ; doit être compatible AGPL pour le catalogue
source = "https://…"              # dépôt public obligatoire pour le catalogue
runtime = "wasm"                  # "wasm" ; "native" est réservé, refusé aujourd'hui

permissions = [
  { kind = "read_document" },
  { kind = "write_document" },
  # { kind = "read_dir" }, { kind = "write_dir" }
  # { kind = "network", hosts = ["api.example.org"] }   # hôtes exacts, pas de joker
  # { kind = "subprocess", program = "tesseract" }
]

[limits]                          # facultatif ; sinon 60000, 512, 1024
timeout_ms = 60000
memory_mib = 512
max_output_mib = 2048

[[actions]]
id = "merge"
label = "Fusionner"
category = "pages"                # pages | process | security | conformance
min_inputs = 2                    # 1 par défaut

[[actions]]                       # exemple d'action avec paramètres
id = "split"
label = "Découper"
category = "pages"

[[actions.params]]
id = "every"                      # unique dans l'action
label = "Pages par partie"
kind = "integer"                  # boolean | integer | text
required = true                   # false par défaut
min = 1                           # bornes : entiers seulement, facultatives
max = 10000
```

## Règles de validation

| Règle | Conséquence |
|---|---|
| `api_version` incompatible avec l'hôte | refusé (`IncompatibleApi`) |
| `runtime = "native"` | refusé (`NativeNotAllowed`) : l'hôte ne lance que du WebAssembly |
| `network` sans hôte ou avec `*` | refusé (`BadNetworkHosts`) |
| une limite à zéro | refusé (`BadLimits`) |
| action ou paramètre sans identifiant, ou déclaré deux fois | refusé (`BadIdentifier`) |
| bornes sur un paramètre non entier, `min` au-dessus de `max` | refusé (`BadParam`) |
| `source` absent | accepté localement, refusé au catalogue |

Au chargement, `fyp-host` refuse en plus :

| Règle | Conséquence |
|---|---|
| `manifest.toml` de plus d'1 Mio | refusé avant lecture complète |
| plusieurs modules d'un même dossier avec le même `id` | tous refusés (`DuplicateId`) |
| caractère de contrôle ou de mise en forme bidirectionnelle (U+202E…) dans un champ texte | refusé |
| limite au-dessus des plafonds de l'hôte (par défaut : 10 min, 4 Gio de mémoire et au plus le budget commun, 4 Gio de sortie) | refusé (`LimitAboveCeiling`) |
| `module.wasm` qui n'est pas une commande WASI (pas d'export `_start` ou `memory`, mémoire partagée, importation autre qu'une fonction) | refusé (`BadModule`) |
| signature du projet absente, illisible, d'une autre clé, ou qui ne correspond pas aux fichiers | refusé avant compilation (`Unsigned`, avec la raison), sauf en mode développeur |
| manifeste changé entre la découverte et le chargement | refusé |
| `module.wasm` de plus de 8 Mio | refusé (`BadModule`) |
| code au-delà des plafonds de forme ci-dessous | refusé avant compilation (`ModuleTooComplex`, qui nomme le plafond) |
| aujourd'hui (`fyp-host` 0.5.0), toute permission autre que `read_document` et `write_document` | refusé (`PermissionUnavailable`) |

### Plafonds de forme du code

Compiler un module ne s'interrompt pas : l'hôte refuse d'avance ce qui
pourrait prendre des minutes ou des gigaoctets (ADR 0003, « Limites
connues »). Le module de fusion, compilé par `rustc` en mode release, en
est loin.

| Plafond | Par fonction | Dans le module |
|---|---|---|
| Taille | 256 Kio | 8 Mio |
| Instructions | 131 072 | 1 572 864 |
| Locales, paramètres compris | 512 | |
| Hauteur de la pile d'opérandes | 256 | |
| Blocs (`block`, `loop`, `if`) | 6 144 | |
| Imbrication des blocs | 512 | |
| Boucles | 1 024 | |
| Imbrication des boucles | 64 | |
| Branchements (`br`, `br_if`, chaque cible d'un `br_table`) | 8 192 | 131 072 |
| Cibles d'un `br_table` | 1 024 | |
| Appels, et instructions compilées comme un appel (`memory.grow`, `memory.copy`, `memory.fill`, `ref.func`, `table.get`…) | 4 096 | 65 536 |
| (Blocs + instructions de branchement) × (locales + hauteur de la pile) | 1 048 576 | |
| (Appels + boucles) × (locales + hauteur de la pile) | 1 048 576 | |
| Valeurs fusionnées : pour chaque bloc que plusieurs chemins quittent, chaque boucle reprise, les locales écrites dedans, plus une | 32 768 | |
| Les mêmes, comptées une fois par chemin | 131 072 | |
| Travail de compilation estimé (ci-dessous) | | 224 000 000 |
| `table.copy`, `table.init`, `table.fill`, `table.grow` | | 16 |
| Blocs typés par un type de fonction (plusieurs valeurs) | aucun | aucun |

Le travail estimé additionne, fonction par fonction :
`(locales + hauteur de la pile) × (valeurs fusionnées comptées par chemin +
16 × (appels + boucles)) + instructions² ÷ 80`. C'est une borne large : le
module de fusion en compte 17 millions et se compile en moins d'une seconde.

| Déclarations du module | Au plus |
|---|---|
| Fonctions, exportations | 8 192 de chaque |
| Types, importations, globales | 1 024 de chaque |
| Paramètres d'un type de fonction | 32 |
| Résultats d'un type de fonction | 4 |
| Tables | 8 |
| Segments d'éléments | 1 024 |
| Éléments de tous les segments | 65 536 |
| Segments de données | 4 096 |

Une fonction trop grosse vient presque toujours d'une fonction générée ou
d'un interpréteur : la découper, ou compiler en optimisant la taille
(`opt-level = "s"`), peut suffire.

## Signature

Un `id` n'est pas une preuve d'origine : n'importe qui peut écrire
`org.fouryoupdf.merge` dans un manifeste. La preuve est `module.minisig`, à
côté des deux autres fichiers : une signature au format
[minisign](https://jedisct1.github.io/minisign/) (Ed25519, avec
préhachage, 4 Kio au plus), faite par la clé du projet et vérifiée sans
réseau. Sans elle, l'hôte refuse le module, quel que soit son `id`.

Une seule signature couvre les deux fichiers. Le message signé est, dans cet
ordre :

1. la ligne `4youpdf-module-v1`, fin de ligne (LF) comprise ;
2. la taille de `manifest.toml` en octets (64 bits, petit-boutiste), puis
   son contenu exact ;
3. la taille de `module.wasm` en octets (de même), puis son contenu exact.

Changer un octet de l'un ou de l'autre annule la signature : signer en
dernier. `python tools/sign_modules.py --secret-key <clé> [dossier…]`
fabrique ce message et le fait signer par `minisign`. Dans le
fichier `.minisig`, la première ligne (« untrusted comment ») et ce qui
suivrait la quatrième ne sont pas couverts, c'est le format qui le veut ;
l'hôte ne s'en sert pas et ne les affiche jamais.

**Pour essayer ton module**, tu n'as pas besoin de signature : `fyp run …
--allow-unsigned` (mode développeur) le lance, dans la même sandbox et avec
les mêmes limites, en rappelant à chaque exécution que rien ne prouve son
origine. N'emploie cette option que pour un module que tu as écrit ou
construit toi-même. `fyp modules <dossier>` dit l'état de la signature de
chaque module.

## Permissions sensibles

`network`, `subprocess`, `write_dir` sont affichées en orange dans l'interface
et confirmées par l'utilisateur à la première exécution. `read_dir` et
`write_dir` ne donnent accès qu'au dossier choisi au moment de l'exécution,
jamais à un chemin fixé par le module.

Pour `network` (ADR 0006), l'accord est gardé pour ce module et rien
d'autre : son identifiant, l'empreinte de son `module.wasm`, sa version et
les hôtes exacts de son manifeste. Un changement de l'un d'eux (autre
binaire, nouvelle version, hôte ajouté ou modifié) redemande l'accord ;
l'utilisateur peut le retirer à tout moment, et il ne vaut jamais pour un
autre module ni pour le logiciel en général. L'hôte ouvre lui-même les
connexions, vers ces seuls hôtes, et refuse tout autre hôte, y compris par
redirection. Un module `native` n'obtient jamais cette permission, et la
ligne de commande refuse les modules qui la demandent.

`read_document` est nécessaire pour recevoir des documents,
`write_document` pour que le document renvoyé soit accepté.

## Exécution

Un module ne voit rien d'autre que ce que l'hôte lui passe :

1. L'hôte vérifie l'action, le nombre de documents (`min_inputs`) et les
   paramètres (déclarés, du bon type, dans leurs bornes, obligatoires
   présents), puis écrit la requête sur l'entrée standard du module.
2. Le module lit la requête, fait son travail et écrit sa réponse sur la
   sortie standard : un document, ou un message d'erreur pour
   l'utilisateur. La sortie d'erreur sert aux diagnostics (64 Kio gardés).
3. L'hôte relit le document par le noyau et n'en garde que la réécriture.

Le format de la requête et de la réponse est décrit dans
`fyp_plugin_api::exchange`. En Rust, `fyp_plugin_api::module::serve` s'en
charge :

```rust
fn main() -> std::process::ExitCode {
    fyp_plugin_api::module::serve(|request| {
        // request.action, request.params, request.documents
        Err(format!("action inconnue : {}", request.action))
    })
}
```

Le module ne dispose ni de fichiers, ni de réseau, ni d'horloge, ni d'aléa
(`random_get` rend une suite fixe) ; toute fonction WASI hors de ce que
l'hôte fournit l'arrête. Les limites sont appliquées pendant l'exécution :
dépasser `timeout_ms`, `memory_mib` ou `max_output_mib` arrête le module
avec une erreur qui nomme la limite. Détails dans l'ADR 0003.

Les limites d'un manifeste bornent une exécution, pas l'hôte : celui-ci
exécute quelques modules à la fois (les autres attendent leur tour, leur
délai ne court qu'au démarrage) et leur fait partager un budget mémoire.
Un module peut donc être arrêté par `HostMemoryExhausted` en restant sous
ses propres limites, quand d'autres occupent le budget ; le relancer plus
tard peut réussir. Déclarer des limites proches du besoin réel laisse de la
place aux autres. Le message d'erreur d'un module est tronqué à 4 Kio et
ses caractères de contrôle sont remplacés.

Les modules de ce dépôt se construisent avec
`python tools/build_modules.py`, qui compile chaque crate de `plugins/` et
copie le binaire en `plugins/<nom>/module.wasm`.

## Compatibilité de version

Tant que `fyp-plugin-api` est en `0.x`, le **mineur** est la frontière de
compatibilité (convention SemVer pré-1.0). À partir de `1.0`, c'est le majeur.
La version 0.2 ajoute les paramètres d'action et le format d'échange : un
module écrit pour 0.1 est refusé.
