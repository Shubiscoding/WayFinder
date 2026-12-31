# DESIGN AUDIT: WayFinder Frontend Polish (Stage 0)

This audit documents every visual, spacing, typographic, and interactive flaw identified in WayFinder's frontend (`index.html`, `style.css`, `script.js`, `settings.html`, `settings.css`, `settings.js`), cross-referenced against the aesthetic lock and desktop scaling requirements (100%, 125%, 150%).

---

## 1. Preserved JavaScript Hooks & Contract
Before any markup or style modification, all JS DOM references were cataloged to guarantee zero regressions:
- **`settings.js` element IDs:** `unsaved-badge`, `feedback-msg`, `btn-save`, `btn-reset-section`, `btn-reset-all`, `anim-enabled`, `anim-duration-num`, `anim-duration-range`, `anim-stagger-num`, `anim-stagger-range`, `anim-easing`, `anim-loading-num`, `anim-loading-range`, `preview-viewport`, `preview-results-list`, `btn-replay-preview`, `crawler-reindex-bar`, `btn-apply-reindex`, `btn-add-root`, `roots-list`, `include-exts-chips`, `input-add-include-ext`, `btn-add-include-ext`, `exclude-exts-chips`, `input-add-exclude-ext`, `btn-add-exclude-ext`, `exclude-dirs-chips`, `input-add-exclude-dir`, `btn-add-exclude-dir`, `crawler-include-hidden`, `crawler-follow-symlinks`, `crawler-watcher-enabled`, `crawler-max-depth`, `gen-hotkey`, `hotkey-restart-badge`, `gen-autostart`, `gen-hide-on-blur`, `gen-max-results-num`, `gen-max-results-range`, `stat-entries`, `stat-size`, `stat-sync`, `stat-config-path`, `btn-open-config`, `btn-rebuild-index`, `confirm-modal`, `modal-title`, `modal-desc`, `modal-cancel`, `modal-confirm`.
- **`settings.js` querySelectors & classes:** `.nav-item` (with `data-page`), `.settings-section` (with `data-page` and `hidden`), `.btn-preset` (with `data-preset`), `.chip-item`, `.chip-remove`, `.root-row`, `.root-path`, `.btn.small.danger`, `.animating`.
- **`script.js` element IDs:** `input`, `chip`, `results`, `menu`, `input2`, `to`, `status`, `error-box`, `error-heading`, `error-msg`, `error-close`, `loading-box`, `loading-msg`, `loading-bar-wrap`, `loading-bar`, `loading-detail`, `loading-hint`, `settings-box`, `settings-path`, `settings-error`, `settings-json`, `settings-open`, `settings-close`.
- **`script.js` querySelectors & classes:** `.launcher`, `.search`, `.pop`, `.active`, `.enter`, `.compact`, `.closing`, `.convert`.

---

## 2. Inconsistent Values Inventory

### Distinct Spacing Values Found:
- **`style.css`:** `0`, `1px`, `2px`, `4px`, `6px`, `8px`, `10px`, `12px`, `14px`, `16px`, `20px`, `24px`, `28px`, `32px`, `18vh`.
- **`settings.css`:** `0`, `1px`, `2px`, `3px`, `4px`, `6px`, `8px`, `10px`, `12px`, `14px`, `16px`, `18px`, `20px`, `22px`, `24px`, `28px`, `36px`, `64px`, `70px`, `140px`, `200px`, `220px`, `240px`, `440px`, `480px`.
- **Off-scale spacing values:** `3px`, `6px`, `10px`, `14px`, `18px`, `22px`, `28px`, `36px`.

### Distinct Font Sizes Found:
- **Silkscreen (intended 8px grid):** `10px`, `11px`, `12px`, `13px`, `14px`, `16px`, `18px`, `22px`, `26px`. (9 different sizes; off-grid sizes cause pixel distortion at 125%/150% scaling).
- **VT323 (body):** `14px`, `16px`, `18px`, `20px`, `22px`, `24px`, `26px`, `28px`. (8 different sizes; lacks hierarchy).

---

## 3. Detailed Audit Table

| ID | File & Selector | Flaw | Fix | Risk |
|---|---|---|---|---|
| A01 | `style.css`, `settings.css`: `@font-face` & `:root` | Duplicated `@font-face` declarations and duplicate `:root` palettes with fragmented variable names (`--body-font` vs raw font stacks). | Extract all fonts, colors, and design tokens into a shared `tokens.css` loaded first by both documents. | None; pure consolidation. |
| A02 | `settings.css`: `.brand`, `.nav-item`, `.sidebar-footer` | Horizontal misalignment on left edge: `.brand` has 20px inset (12+8), `.nav-item` has 24px inset (12+12), footer has 20px inset. | Unify sidebar padding to `var(--s4)` (16px) and align all children to the exact same left baseline. | None; cleaner sidebar. |
| A03 | `settings.css`: `.nav-tag` | Nav tags (`#anim`, `#craw`, `#gen`, `#info`) have varying character lengths and no fixed column width, causing `.nav-label` to stagger horizontally. | Give `.nav-tag` a fixed width (`44px`, `display: inline-block`) so all section labels align in a crisp vertical column. | Low; inspect text fit. |
| A04 | `settings.css`: `.content` | No `max-width` on content column; stretching to entire window width on wide displays. No `scrollbar-gutter: stable`, causing 16px layout shift when switching between long and short tabs. | Set `max-width: 720px;` and `scrollbar-gutter: stable;` on `.content`. | None; prevents tab jumping. |
| A05 | `settings.css`: `.toggle-group` vs `.form-group` | Only checkboxes have dividers (`border-bottom: 1px solid var(--line); padding-bottom: 14px;`). Numeric, range, and select rows have no divider, creating irregular rhythm. | Standardize onto a unified `.setting-row` pattern: label + hint on left, control on right, single subtle divider between rows, none on `:last-child`. | Low; keep existing IDs. |
| A06 | `settings.css`: `.card`, `.stat-card`, `.notice-bar` | 1px borders used on cards, inputs, and chips while app shell and buttons use 2px borders. Creates blurry rendering at 125%/150% scaling. | Use `var(--bw: 2px)` for all containers, inputs, chips, and cards. Reserve `var(--bw-subtle: 1px)` strictly for internal row dividers. | None; sharp pixel appearance. |
| A07 | `settings.css`: `.preview-launcher`, `.modal-box`, `style.css`: `.settings-content` | Blurred box-shadows (`box-shadow: 0 4px 16px rgba(0,0,0,0.6)` and `0 12px 32px rgba(0,0,0,0.8)`), directly violating the aesthetic lock rule against soft/blurred shadows. | Replace with hard-offset solid shadows: `var(--shadow-hard: 4px 4px 0 var(--line))` and `var(--shadow-modal: 8px 8px 0 var(--bg))`. | None; reinforces retro style. |
| A08 | `settings.css`: `.preview-*` vs `style.css`: `.results li` | Preview markup and styling does not match the real launcher: preview uses 11px badges, 18px text, 10px search padding; launcher uses 12px tags, 24px title, 14px padding. | Refactor `.preview-*` to reuse real launcher tokens (identical paddings, typography, tag widths, line heights). | Low; ensure animation stays synced. |
| A09 | `settings.css`: `:focus-visible` | Missing focus rings on `.nav-item`, `.btn`, `.btn-preset`, `.pixel-input`, `.pixel-select`, range slider, and `.chip-remove`. Crucially, `.toggle-checkbox` is visually hidden with no focus state on `.toggle-box`. | Add high-contrast `--focus: 2px solid var(--lime)` ring on `:focus-visible`, and link `.toggle-checkbox:focus-visible + .toggle-box`. | None; required for a11y. |
| A10 | `settings.css`, `style.css`: `:active` & `:disabled` | Buttons lack tactile `:active` press state and use `filter: brightness(1.2)` on hover (violates "no filters" rule). No `:disabled` state for Save button. | Replace brightness filter with color shift; add `:active` tactile offset (`transform: translate(2px, 2px)` with reduced shadow); add `:disabled` styling. | None. |
| A11 | `settings.css`: `input[type="range"]` | Range slider uses basic WebKit styling with unstyled progress, missing thumb hover/active states, and no Firefox moz-range-progress styling. | Add styled track (6px), square thumb (16px) with lime highlight, hover border, and focus ring. | Low; test both browser engines. |
| A12 | `settings.css`: `.chip-remove`, `.btn-preset`, `.btn.small` | Click target sizes are too small (`.chip-remove` is 14px font with 0 padding; `.btn-preset` is 3px vertical padding). Fails 24px minimum hit target rule. | Expand touch/click hit area to at least 24px × 24px using padding or pseudo-elements without inflating visual size. | None; better ergonomics. |
| A13 | `settings.css`: `body` `user-select: none;` | Full window has `user-select: none`, preventing user from selecting or copying the database path or config file location in `#stat-config-path`. | Add `user-select: text; -webkit-user-select: text;` to inputs and readable text boxes. | None; fixes copyability. |
| A14 | `settings.css`: `#anim-easing` options | Select dropdown displays raw mathematical string `cubic-bezier(0.22, 1, 0.36, 1) [Snappy]` inside the UI. | Keep the exact option value unchanged, but format the visible label cleanly as `Snappy (cubic-bezier)`. | Low; value attribute unchanged. |
| A15 | `settings.css`: `@media (prefers-reduced-motion: reduce)` | Reduced motion query is present in `style.css` but completely missing in `settings.css`. Preview still triggers transition animations. | Add `@media (prefers-reduced-motion: reduce)` block disabling preview and UI animations in `settings.css`. | None; accessibility compliance. |
| A16 | `settings.css`: `.bottom-bar` on About page | Bottom action bar (Save, Reset section, Reset all) is permanently displayed even when navigating to the About page where no settings exist. | Update bottom bar visibility or disable buttons when active tab is `about`. | Low; clean JS page check. |
| A17 | `settings.css`: `.stats-grid` | Fixed `repeat(3, 1fr)` without minimum width can clip numbers on narrow windows or at 150% scaling. | Use `grid-template-columns: repeat(auto-fit, minmax(160px, 1fr));` with `min-width: 0;` on `.stat-number`. | None; responsive metrics. |
| A18 | `style.css`: footer key hints & status | Key hints and status span in launcher footer have misaligned vertical baselines and irregular gaps. | Align onto flex baseline with `gap: var(--s4)` and consistent body font size. | None; cleaner footer. |
| A19 | `index.html`: `.settings-box` (lines 69-84) | Dead code: in-launcher modal from Phase 5.5.5 replaced by dedicated `settings.html` window. | Retain markup for Stage 0; schedule removal in Stage 3 after confirmation. | Zero risk (kept intact for now). |

---

## 4. Proposed Shared Token Scale (`tokens.css`)

### 1. Spacing Scale (4px Base Grid)
```css
:root {
    --s1: 4px;   /* Fine spacing, chip inner gaps, micro borders */
    --s2: 8px;   /* Element gaps, chip padding, small margins */
    --s3: 12px;  /* Compact container padding, input horizontal padding */
    --s4: 16px;  /* Standard container padding, form row spacing, grid gaps */
    --s5: 24px;  /* Page padding, section headers, card padding */
    --s6: 32px;  /* Major section margins, modal padding */
}
```

### 2. Border Widths
```css
:root {
    --bw: 2px;         /* Standard chunky border: panels, cards, buttons, inputs, tags */
    --bw-subtle: 1px;  /* Subtle internal dividers between setting rows only */
}
```

### 3. Typography Scale
Built strictly on Silkscreen's 8px grid and VT323's clean body sizes:
- **Silkscreen (`var(--pixel)`):**
  - `--fs-pixel-sm: 8px;` — Micro badges, schema badge, nav tags (`#anim`).
  - `--fs-pixel-md: 16px;` — Standard labels, button text, card headers, section titles.
  - `--fs-pixel-lg: 24px;` — Large headings, app logo, modal titles.
- **VT323 (`var(--body)`):**
  - `--fs-body-sm: 18px;` — Hints, subtext, key hints, status messages.
  - `--fs-body-md: 22px;` — Regular body text, section descriptions, search results.
  - `--fs-body-lg: 26px;` — Search input text, large prompt, stat numbers.

### 4. Interactive & Elevation Tokens
```css
:root {
    --focus: 2px solid var(--lime);
    --focus-offset: 2px;
    --shadow-hard: 4px 4px 0 var(--line);
    --shadow-modal: 8px 8px 0 var(--bg);
}
```
