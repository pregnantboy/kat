---
version: 1
slug: "kat-ui-menubar"
primary_target: "kat-ui-menubar"
related_targets: []
---

# Surface: kat ui menu bar popover

Mode: Operate. Mockups live on the design canvas https://claude.ai/artifact/2yRq8wrDnZsakSa2CPViLC; the shipping build is native AppKit (NSStatusItem + NSPopover).

Audience and task: a Mac developer frees a port or quits heavy apps in seconds, from the menu bar. States that matter: selection, pending quit, dust on death, locked rows, still-open notice, force quit/kill confirm.

Constraints: standard controls only (segmented tabs, search field, checkboxes, switch, push buttons, native NSMenu). Light and dark follow macOS. Guardrail from the user: must not be too cute to trust; force quit and kill stay serious.

## Direction contract

THESIS: kat is a pocket pet that keeps your Mac tidy. The popover is the pet's handheld: a ginger plastic shell around an LCD screen where the work happens. It refuses the stock grey macOS popover with one blue accent.

OWN-WORLD: ginger shell (#E9823A light, #7A3A14 dark) holds header and footer; the list sits on an LCD field (#DCE3C8 light, #263022 dark) inked in olive-black (#232A1C) or pale LCD green (#D6E4B4). Numbers (ports, memory, counts) in the system face with fixed-width digits, medium weight; the pixel face was dropped as illegible at popover sizes. Names in the system face. Memory is a 10-segment LCD bar. The cursor row is LCD-inverted. Destructive actions use a plain red ink (#B3261E) and plain words, never the kitten.

STORY: the visitor glances, sees what is heavy or holding a port, ticks rows, quits. The kitten watches the selection and swats when the quit goes out; dead rows dissolve into pixel dust.

FIRST VIEWPORT: header shell 92px: left an inset LCD window with the full-colour pixel kitten (19×12 sprite at 4px) and a one-line pixel status ("eyeing 1.4 GB"); right the Apps/Ports segmented control and refresh. Below, the LCD list with filter field and rows. Footer shell: background switch left, Force Quit… and the primary Quit N right.

FORM: Pocket pet, user's pick 1 of 4 from the direction round. seed: none (pinned) "Handheld virtual-pet world: pale LCD green panel with the ginger pixel kitten living in the header. It reacts to what you select, swats on quit, and rows dissolve into pixel dust."

FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance
