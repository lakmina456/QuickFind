# Accessibility

QuickFind aims at WCAG 2.1 AA. This page records what is in place and what still needs testing,
so a VPAT (accessibility conformance report) can be written from it.

## In place

- **Screen readers (4.1.2 Name, Role, Value).** The window is exposed through AccessKit: UI Automation
  on Windows (Narrator, NVDA, JAWS) and NSAccessibility on macOS (VoiceOver). Every drawn control
  has a role and a name: buttons, file-type pills, the Size and Modified dropdowns, the filter chips in the search box, the search options
  (Regex, Diacritics, Match path, Whole words, Match case), sidebar rows with their counts, column
  headers with their sort order, the window buttons, the update badge and command palette rows.
  Toggles report whether they are on. Each result row reads as "name, in folder" with its
  selected state.
- **Visible focus (2.4.7).** Drawn controls and result rows show a 2 px accent ring while they have
  keyboard focus.
- **Keyboard (2.1.1).** Tab moves through the search box, options, pills, dropdowns, sidebar, results and
  inspector buttons; Enter or Space activates the focused control. Shortcuts are listed in Help.
- **Text size.** Ctrl+Plus and Ctrl+Minus zoom; the app follows the Windows text size, light/dark and
  contrast settings.

## Not yet

- Linux (AT-SPI) screen-reader support waits for the eframe upgrade (see `app/deny.toml`).
- Not yet tested with Narrator, NVDA, JAWS or VoiceOver on real machines. Do that before
  publishing a VPAT, and record the results here.
- Announcing the result count when it changes (a live region) is not done yet.
