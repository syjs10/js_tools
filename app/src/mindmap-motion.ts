/** Animate layout changes without changing SVG geometry or export output. */
export function createMindmapMotion(host: HTMLElement) {
  let previous = new Map<string, { element: Element; transform: string }>();
  const animations = new Set<Animation>();
  const reduced = () =>
    window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  function finish() {
    for (const animation of animations) animation.cancel();
    animations.clear();
  }
  function update(map: any) {
    const next = new Map<string, { element: Element; transform: string }>();
    const visit = (node: any) => {
      if (!node) return;
      const element = node.group?.node as Element | undefined;
      if (element && node.uid) {
        const transform =
          element.getAttribute("transform") || "matrix(1,0,0,1,0,0)";
        next.set(node.uid, { element, transform });
        const old = previous.get(node.uid);
        if (
          !reduced() &&
          previous.size &&
          typeof element.animate === "function"
        ) {
          if (old && old.transform !== transform) {
            const animation = element.animate(
              [{ transform: old.transform }, { transform }],
              { duration: 240, easing: "cubic-bezier(.22,1,.36,1)" },
            );
            animations.add(animation);
            animation.onfinish = () => animations.delete(animation);
          } else if (!old) {
            const animation = element.animate(
              [{ opacity: 0 }, { opacity: 1 }],
              { duration: 220, easing: "ease-out" },
            );
            animations.add(animation);
            animation.onfinish = () => animations.delete(animation);
          }
        }
      }
      for (const child of node.children ?? []) visit(child);
    };
    visit(map.renderer.root);
    previous = next;
    host.dataset.motion = "mindnode";
  }
  return {
    update,
    finish,
    destroy() {
      finish();
      previous.clear();
    },
  };
}
