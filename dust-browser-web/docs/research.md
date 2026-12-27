# Research & decisions

- [Dust desktop README](https://github.com/24kJoe/Dust-Browser/blob/main/README.md) and browser Cargo manifest: Rust 0.9.0 source version, Microsoft Edge WebView2, Windows 11, local profile storage and local filter lists. The source version is not a published release. The GitHub releases API returned an empty array at implementation time.
- [Next.js static export](https://nextjs.org/docs/app/guides/static-exports) and [Route Handlers](https://nextjs.org/docs/app/getting-started/route-handlers): Next.js 16 App Router is the source architecture. The hosting adapter exports marketing pages and uses the same API handler in a Worker, because query-dependent route handlers cannot be exported as static files.
- [GitHub releases REST API](https://docs.github.com/en/rest/releases/releases) — source published metadata and installer URLs instead of fabricated files.
- [The Update Framework](https://theupdateframework.io/) — production update clients must independently verify metadata, expiry, trusted roots, rollback and freeze protection. The provided API is a fail-closed signed-envelope transport, not a complete TUF client.
- [Microsoft SmartScreen reputation](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation) — use an authorized signing service and reputation-building distribution; a signature alone does not guarantee that warnings disappear.
- No ORM, database, authentication, social engine, realtime service, analytics or AI SDK is needed for this scope. React, Next, Tailwind, Lucide, Zod and SemVer are the only runtime packages; CSS handles lightweight motion. esbuild is a deployment adapter dependency.

## Browser websites and help-center design (2026-12-26)

Reviewed the public product and support experiences of these browser projects. These are inspiration for structure and interactions, not copies of their assets or interfaces.

| Browser | Official product / support pages | Useful design pattern |
|---|---|---|
| Chrome | [Arabic product](https://www.google.com/intl/ar_eg/chrome/) · [Help](https://support.google.com/chrome/) | Product-first hero, a prominent help entry point, search and common-task shortcuts. |
| Microsoft Edge | [Product](https://www.microsoft.com/en-us/edge) · [Support](https://support.microsoft.com/en-us/microsoft-edge) | Search, common tasks, topic navigation and troubleshooting. |
| Firefox | [Product](https://www.firefox.com/) · [Support](https://support.mozilla.org/en-US/products/firefox) | Knowledge base organized by topic and popular user tasks; official search results supplement the support site because its interactive page presented a verification challenge. |
| Brave | [Product](https://brave.com/) · [Help](https://support.brave.com/) | Dedicated search hero, illustrated categories and recommended reading. |
| Vivaldi | [Product](https://vivaldi.com/) · [Help](https://help.vivaldi.com/) | Platform-specific guidance and separate developer/community support. |
| Opera | [Product](https://www.opera.com/) · [Help](https://help.opera.com/en/latest/) | Navigable guide, popular tasks, FAQ and problem reporting. |
| Safari | [Product](https://www.apple.com/safari/) · [Support](https://support.apple.com/safari) | Task-led support and troubleshooting grouped around user goals. |
| Arc | [Product](https://arc.net/) · [Help](https://resources.arc.net/) | Product-specific mental model; not used as a model for active support availability. |
| Zen | [Product](https://zen-browser.app/) · [Docs](https://docs.zen-browser.app/) | Product feature imagery, distinct documentation and nested navigation. |

Dust decisions: preserve the copper-and-sand identity and original illustrations, present visible high-value feature compositions, place Help in product navigation, and separate user guidance from technical documentation. Help is task-oriented, bilingual, searchable with weighted Arabic/English matches, and includes deep-linkable category and article pages, mobile layouts, contextual related articles, local feedback and a user-reviewed issue report. No fake AI assistant, search traffic collection, live chat, or automated issue posting.

Source evidence: [README](https://github.com/24kJoe/Dust-Browser/blob/main/README.md), [settings implementation](https://github.com/24kJoe/Dust-Browser/blob/main/crates/browser/ui/settings.js), [browser interface](https://github.com/24kJoe/Dust-Browser/blob/main/crates/browser/ui/index.html), [panels](https://github.com/24kJoe/Dust-Browser/blob/main/crates/browser/ui/panels.js), [keyboard shortcuts](https://github.com/24kJoe/Dust-Browser/blob/main/crates/browser/ui/keys.js). Current source includes isolated profiles, tab sleep, Focus preset durations, filter lists and exceptions, password save/import/management, and extension management subject to WebView2 compatibility. Custom Focus duration, screen-time dashboard, drag-detached profiles, expanded split-view workflows, passkey management and password checkup remain unconfirmed or planned. Site documentation does not promise an installer, release, or completed native feature.

## Product design correction — source-led design, 2026-12-26

The original website featured decorative pastel panels, repeated tiles, a generic browser sidebar and marketing-first headlines. Revised design references:
- [Zen browser](https://zen-browser.app/): focused product demonstrations with one interactive feature selector instead of speculative generic visuals.
- [Firefox Desktop](https://www.firefox.com/en-US/browsers/desktop/): direct OS-specific download action and compatibility information.
- [Vivaldi's design direction](https://vivaldi.com/blog/vivaldi-on-desktop-8-0/): a cohesive layered visual system rather than unrelated individual components.
- [Chrome](https://www.google.com/intl/ar_eg/chrome/): product-oriented hierarchy; visitor can find install and help without digging.
- [Nielsen Norman Group, Visual Design Principles](https://www.nngroup.com/articles/principles-visual-design/): relative scale, balance, contrast and purposeful hierarchy.

Dust-specific decisions: neutral light and dark surfaces, one warm accent, local Manrope and Noto Sans Arabic fonts (licenses included), clear direct copy, native-scale browser controls, textual feature lists and a support knowledge base with uncluttered navigation. No promotional claims beyond verified source capabilities. The browser preview is a webpage simulation based on actual [index.html](https://github.com/24kJoe/Dust-Browser/blob/main/crates/browser/ui/index.html), [ui.css](https://github.com/24kJoe/Dust-Browser/blob/main/crates/browser/ui/ui.css), [ui.js](https://github.com/24kJoe/Dust-Browser/blob/main/crates/browser/ui/ui.js) and [settings.js](https://github.com/24kJoe/Dust-Browser/blob/main/crates/browser/ui/settings.js). It is not a screenshot of a running Windows binary. Source-backed details: profiles are horizontal, tabs and address bar match the code's arrangement, the homepage has optional clock, search and shortcuts, and settings are in a right-side panel in LTR. The public scene posters are direct renderings of Dust's own [scenes.js](https://github.com/24kJoe/Dust-Browser/blob/main/crates/browser/ui/scenes.js) shader and palette using Mesa EGL, with a reproducible rendering script. Posters replace the generated wallpaper and require no client WebGL or external image loading.

### Motion and visual clarity
- [Chrome product website](https://www.google.com/intl/ar_eg/chrome/): study product-first hierarchy, whitespace, affirmative CTA and visual demonstration, without reproducing the interface or brand.
- [View Transition API](https://developer.mozilla.org/en-US/docs/Web/API/View_Transition_API): progressive enhancement for theme changes; route entry animations do not block navigation.
- [Intersection Observer API](https://developer.mozilla.org/en-US/docs/Web/API/Intersection_Observer_API): one-shot viewport reveal instead of scroll event polling.
- [Animations guide](https://web.dev/articles/animations-guide): prioritize transform and opacity; avoid animating layout coordinates. Respect reduced motion and leave content visible if JS or an animation API is unavailable.
