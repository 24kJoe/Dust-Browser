# Dust website product audit

Reviewed December 26, 2026. The reference sites informed information architecture, not copied layouts, assets, claims or branding.

| Reference | Pattern | Dust implementation |
|---|---|---|
| [Chrome](https://www.google.com/intl/ar_eg/chrome/) | Product-led navigation, concise benefit storytelling | Feature hub, distinct capability pages, original Dust preview |
| [Firefox](https://www.mozilla.org/en-US/privacy/firefox/) | Explain data practices; explicit platform compatibility | Privacy page, system requirements, local detection |
| [Edge support](https://support.microsoft.com/en-us/edge/getting-the-latest-microsoft-edge-update-just-got-easier) | Installation and update guidance | Help guides, update center, actual API checks |
| [Brave download](https://brave.com/download/) | Stable/beta/nightly; instructions | Custom channel selection, publication-aware downloads, verification step |
| [Vivaldi features](https://vivaldi.com/features/) | Group product capabilities around user workflows | Productivity and personalization pages |
| [Opera help](https://help.opera.com/en/latest/features/) | Actionable feature-specific assistance | Guides connected to feature pages |
| [WAI APG](https://www.w3.org/WAI/ARIA/apg/patterns/combobox/examples/combobox-select-only/) | Select-only keyboard-operable combobox | Reusable select, listbox, focus state, typeahead, outside dismissal, RTL placement |

## Implemented
- Custom select, search field, form input, textarea, button, dropdown navigation, animated accordion and dialog. Semantic controls retained for keyboard and assistive technology.
- Product navigation grouped by purpose, distinct pages for personalization, productivity, protection and passwords/extensions.
- Compatibility requirements, authenticated update checker, release filtering behavior, artifact review and accessibility information. 
- Existing support center, blog, developer API, status, privacy, terms and roadmap remain accessible.
- English, Spanish and Arabic, RTL, persistent theme, focus indication, reduced motion.

## Launch dependencies that cannot be invented
- Signed and publicly distributable production installers, independently trusted update public key and signed manifest, desktop integration/verification.
- Valid support inbox or ticketing backend plus retention rules; until then reports remain local.
- Owner-approved privacy notice, legal terms, legal entity/contact information, trademark and distribution terms.
- Verified performance reports, formal accessibility audit, supported CPU/OS matrix and measured minimum memory/storage requirements.
- No enterprise, sync, iOS/macOS/Linux, or promised support SLA claims until those capabilities really exist.
- No private repository token in site code. Signed manifest becomes authoritative when configured.

## Adaptive layout follow-up
- [web.dev responsive layout](https://web.dev/articles/responsive-web-design-basics) and [typography](https://web.dev/learn/design/typography): use full available canvas with fluid logical gutters; preserve readable measures for help and legal content instead of stretching paragraphs across a monitor.
- [W3C internationalization](https://www.w3.org/International/questions/qa-html-dir.html) and [Arabic layout requirements](https://www.w3.org/International/alreq/): set base direction before initial paint, use Arabic typography, avoid letter spacing, isolate mixed Latin identifiers and use logical properties.
- [GOV.UK question pages](https://design-system.service.gov.uk/patterns/question-pages/): do not ask for unnecessary fields. Download starts with local detection and hides advanced selectors behind user-controlled disclosure. Support report requires only summary and description, with optional editable device details, a review step, and local export. Removed local-only article ratings that never reached support, duplicate help landing tiles, and redundant homepage resource promotion.
- [Google page experience](https://developers.google.com/search/docs/appearance/page-experience): maintain clear main content and avoid unsolicited popups, stock cookie banners when not needed, artificial notifications and newsletter forms without a service.
