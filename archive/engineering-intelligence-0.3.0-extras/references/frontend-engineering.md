# Frontend checklist

**State.** One source of truth. Derive instead of copying. Server data belongs in the query cache, shareable view state in the URL. Effects synchronise with outside systems, not with other state.

**Async.** Loading, empty, error and retry states exist. Stale responses are ignored or cancelled. Buttons guard against double submission. Optimistic updates roll back.

**Rendering.** Stable keys from data. Measure with the framework's profiler before memoising. Virtualise long lists. Avoid layout reads and writes in turn.

**Server rendering.** No browser globals, time, locale or random values that differ between server and client. Know which code ships to the browser: no secrets in public variables or client components.

**Accessibility.** Native elements first. Every input has a label. Everything works by keyboard with visible focus. Dialogs trap and restore focus. Status changes are announced. Contrast 4.5:1 for text. Respect reduced motion.

**Layout.** Long words, large text, narrow screens, right-to-left if supported. Reserve space for images.

**Security.** No unsanitised HTML injection. Check URLs before using them as links. Tokens in memory or HttpOnly cookies rather than local storage. The client hides actions; the server forbids them.

**Performance.** Measure LCP, INP and CLS on a production build. Split by route, size images, check what a dependency adds.

**By framework.** React: stale closures, missing dependencies, state set during render. Vue: lost reactivity by destructuring, watcher loops. Angular: unsubscribed observables, change-detection strategy. Svelte: behaviour differs between versions 4 and 5. Next.js: caching defaults differ by major version, so check the installed one.

**Tests.** Query by role and label, act as the user does, mock at the network edge.
