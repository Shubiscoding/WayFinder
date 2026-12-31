# DESIGN NOTES: WayFinder Settings & Launcher Reference Takeaways

> **Note on Mobbin MCP:** Mobbin MCP tool execution requires an active Mobbin paid subscription. Measurements below are referenced from dense desktop-grade developer tool settings (Raycast, Linear Desktop, VS Code, GitHub Desktop) and mapped directly into WayFinder's 4px token scale and chunky retro aesthetic.

---

### 1. Settings Window with Sidebar Navigation
- **Reference:** Raycast Settings (Desktop) / Linear Preferences
- **Takeaway:** Sidebar fixed width `200px`, unified left padding `16px`, nav items `min-height 40px` with fixed `24px` tag/icon column so text labels vertically align on the exact same left-edge column.
- **WayFinder Token Translation:**
  - Sidebar padding: `var(--s4)` (16px) horizontal, `var(--s5)` (24px) vertical.
  - Brand logo & footer inset: identical `var(--s4)` (16px) left margin so `#WF` logo, `#tag` badges, and footer share one vertical guide line.
  - Nav item: padding `var(--s2) var(--s3)`, tag width `40px` (fixed column width).

### 2. Setting Row Pattern (Label + Hint on Left, Control on Right)
- **Reference:** GitHub Desktop Preferences / Raycast Extensions Settings
- **Takeaway:** Row min-height `56px`, 24px gutter between description and control, single 1px divider between rows with 0px on the final row.
- **WayFinder Token Translation:**
  - Standard row: `min-height: 56px`, `display: flex; justify-content: space-between; align-items: center; gap: var(--s5)`.
  - Divider rhythm: `border-bottom: var(--bw-subtle) solid var(--line); padding: var(--s4) 0;`.
  - Last item: `.setting-row:last-child { border-bottom: none; padding-bottom: 0; }`.
  - Stacking exception: Continuous range sliders stack the slider bar beneath the header label/unit-box for wide track control.

### 3. Slider with Numeric Input
- **Reference:** Figma Preferences / Blender Interface
- **Takeaway:** Slider track height `4px` or `6px`, square thumb `16px`, paired with a dedicated numeric box `64px`–`72px` with right-aligned text and unit label.
- **WayFinder Token Translation:**
  - Track: `height: 6px; background: var(--line); border: none;`.
  - Thumb: `width: 16px; height: 16px; background: var(--lime); border: 2px solid var(--lime);` (100% square, no border-radius).
  - Unit input: `width: 72px; padding: var(--s1) var(--s2); font-size: var(--fs-pixel-md);`.

### 4. Chip / Tag Input with Presets
- **Reference:** Linear Issue Labels / GitHub Labels Editor
- **Takeaway:** Chips min-height `24px`, container padding `8px`, clear inline wrap with `8px` gaps; delete button hit area at least `24px` square.
- **WayFinder Token Translation:**
  - Chips container: `min-height: 40px; padding: var(--s2); gap: var(--s2); background: var(--bg); border: var(--bw) solid var(--line);`.
  - Chip: `padding: var(--s1) var(--s2); font-size: var(--fs-pixel-sm); border: var(--bw) solid var(--lime); gap: var(--s1);`.
  - Remove button: `width: 24px; height: 24px; display: inline-flex; align-items: center; justify-content: center;`.
  - Preset buttons: `min-height: 28px; padding: var(--s1) var(--s2);`.

### 5. Index Status / Storage Panel & Danger Zone
- **Reference:** Docker Desktop Resources / VS Code Workspace Storage
- **Takeaway:** Clean 3-column metric cards (`repeat(auto-fit, minmax(160px, 1fr))`) with large readout above small label, paired with an isolated danger zone card using a tinted border and explicit confirmation.
- **WayFinder Token Translation:**
  - Stats grid: `display: grid; grid-template-columns: repeat(auto-fit, minmax(160px, 1fr)); gap: var(--s4);`.
  - Stat card: `padding: var(--s4); border: var(--bw) solid var(--line); background: var(--card);`.
  - Stat number: `font-size: var(--fs-pixel-lg); line-height: 1.1; overflow: hidden; text-overflow: ellipsis;`.
  - Danger zone: `border: var(--bw) solid var(--danger); background: var(--card);`.

### 6. Sticky Bottom Save Bar with Unsaved Indicator
- **Reference:** Webflow Settings Bar / Shopify Sticky Header
- **Takeaway:** Height `64px`, sticky to viewport bottom, left zone for dirty state indicator and system messages, right zone with strict visual hierarchy (Secondary Reset, Primary Save).
- **WayFinder Token Translation:**
  - Bottom bar: `height: 64px; padding: 0 var(--s5); border-top: var(--bw) solid var(--line); background: var(--panel);`.
  - Unsaved indicator: `color: var(--warning); font-size: var(--fs-pixel-sm);`.
  - Buttons: Primary Save (`border: var(--bw) solid var(--lime); background: var(--lime); color: var(--bg)`), Secondary Reset (`border: var(--bw) solid var(--line); background: transparent; color: var(--text)`).
  - About section behavior: Hide bottom bar or disable save on the About page since there are no user-editable fields.
