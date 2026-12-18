# Accessibility conformance report (draft)

> Draft based on VPAT® 2.5, WCAG edition. **Not yet valid for procurement:** QuickFind has not been
> tested with screen readers on real machines. Each row below states what is built; the conformance
> level for rows marked *Not evaluated* is to be filled in after testing with Narrator, NVDA, JAWS and
> VoiceOver, as [accessibility.md](accessibility.md) describes. "VPAT" is a registered mark of the
> Information Technology Industry Council (ITI).

| | |
|---|---|
| Product | QuickFind {VERSION} for Windows |
| Report date | {DATE} |
| Contact | {CONTACT} |
| Evaluation methods | Code review of the accessibility tree (AccessKit) and keyboard handling. Assistive-technology testing: not done yet |
| Standard | WCAG 2.1 levels A and AA |

Terms: *Supports*, *Partially supports*, *Does not support*, *Not applicable*, *Not evaluated*.

## WCAG 2.1 level A

| Criterion | Level | Remarks |
|---|---|---|
| 1.1.1 Non-text content | Not evaluated | Icon buttons have names in the accessibility tree; file-type icons are decorative next to the file name |
| 1.3.1 Info and relationships | Not evaluated | Controls expose roles; result columns are drawn as rows of text, and header-to-cell relationships are not exposed as a table |
| 1.3.2 Meaningful sequence | Not evaluated | Reading order follows layout order |
| 1.3.3 Sensory characteristics | Not evaluated | |
| 1.4.1 Use of colour | Not evaluated | Selection uses a fill and a ring; match highlighting uses colour and weight |
| 2.1.1 Keyboard | Not evaluated | All controls reachable with Tab; Enter or Space activates; shortcuts listed in Help |
| 2.1.2 No keyboard trap | Not evaluated | Escape closes dialogs and the launcher |
| 2.1.4 Character key shortcuts | Not evaluated | |
| 2.4.1 Bypass blocks | Not applicable | Desktop application |
| 2.4.2 Page titled | Supports | Window title "QuickFind" |
| 2.4.3 Focus order | Not evaluated | |
| 2.5.3 Label in name | Not evaluated | |
| 3.2.1 On focus / 3.2.2 On input | Not evaluated | Typing filters results; no change of window or context |
| 3.3.1 Error identification | Not evaluated | Errors shown as text in the status area |
| 4.1.2 Name, role, value | Not evaluated | AccessKit exposes names, roles and toggle states for drawn controls |

## WCAG 2.1 level AA

| Criterion | Level | Remarks |
|---|---|---|
| 1.4.3 Contrast (minimum) | Not evaluated | To be measured in light, dark and high-contrast modes |
| 1.4.4 Resize text | Supports | Ctrl+Plus/Minus zoom; follows the Windows text-size setting |
| 1.4.10 Reflow | Not evaluated | |
| 1.4.11 Non-text contrast | Not evaluated | Focus ring is 2 px in the accent colour |
| 1.4.13 Content on hover or focus | Not evaluated | |
| 2.4.6 Headings and labels | Not evaluated | |
| 2.4.7 Focus visible | Not evaluated | 2 px accent ring on the focused control or row |
| 4.1.3 Status messages | Does not support | Result count changes are not announced yet (planned live region) |

## Known gaps

- Result count is not announced when it changes.
- Linux has no screen-reader support yet.
- Assistive-technology testing has not been done.
