// The part of PostHog this site uses, split into its own chunk (`analytics.ts` imports it lazily). Bringing in an
// extension with a static import drops the extension bundles this site does not use; importing them dynamically as well
// would ship them all.
// 이 사이트가 쓰는 PostHog 조각이다. 따로 떼어 받는다(`analytics.ts` 가 늦게 import 한다). 확장을 정적 import 로
// 들여와야 쓰지 않는 확장 묶음이 빠진다 — 확장까지 동적 import 로 받으면 전부 딸려 온다.
import { AnalyticsExtensions } from "posthog-js/dist/extension-bundles";

export { default as posthog } from "posthog-js/dist/module.slim";
export const webVitalsAutocapture = AnalyticsExtensions.webVitalsAutocapture;
