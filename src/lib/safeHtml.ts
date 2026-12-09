// Mod descriptions come from GameBanana: arbitrary user HTML. Never render it unsanitized —
// the page can call every app command (delete mods, write files, launch games).
import DOMPurify from "dompurify";
import type { MouseEvent } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";

const SAFE_LINK = /^(?:https?:|mailto:)/i;
const SAFE_IMAGE = /^https:/i;
/** Inline styles may color and align text, but must not cover the app (overlays, fixed panels). */
const UNSAFE_STYLE = /position|fixed|sticky|z-index|url\s*\(|expression|behavior|@import/i;

let hooked = false;

function installHooks() {
  if (hooked) return;
  hooked = true;
  DOMPurify.addHook("afterSanitizeAttributes", (node) => {
    if (!(node instanceof Element)) return;
    const style = node.getAttribute("style");
    if (style && UNSAFE_STYLE.test(style)) node.removeAttribute("style");
    if (node.tagName === "A") {
      const href = node.getAttribute("href") ?? "";
      if (!SAFE_LINK.test(href)) node.removeAttribute("href");
      node.removeAttribute("target");
      node.setAttribute("rel", "noopener noreferrer");
    }
    if (node.tagName === "IMG") {
      const src = node.getAttribute("src") ?? "";
      if (!SAFE_IMAGE.test(src)) node.removeAttribute("src");
      node.setAttribute("loading", "lazy");
    }
  });
}

export function sanitizeGbHtml(html: string): string {
  installHooks();
  return DOMPurify.sanitize(html, {
    USE_PROFILES: { html: true },
    FORBID_TAGS: ["style", "form", "input", "button", "textarea", "select", "option", "iframe", "frame", "object", "embed", "svg", "math", "base", "meta", "link"],
    FORBID_ATTR: ["srcset", "action", "formaction"],
  });
}

/** Links inside a description open in the browser, never inside the app window. */
export function openDescriptionLink(e: MouseEvent<HTMLElement>) {
  const link = (e.target as HTMLElement).closest("a");
  if (!link) return;
  e.preventDefault();
  const href = link.getAttribute("href") ?? "";
  if (SAFE_LINK.test(href)) void openUrl(href);
}
