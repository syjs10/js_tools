/** Mostly straight branch bodies with short curved joins, as in MindNode. */
export function mindnodeBranchPath(
  x1: number,
  y1: number,
  x2: number,
  y2: number,
): string {
  const dx = x2 - x1,
    dy = y2 - y1;
  if (Math.abs(dy) < 1) return `M ${x1},${y1} L ${x2},${y2}`;
  const direction = Math.sign(dx) || 1,
    sy = Math.sign(dy),
    radiusX = Math.min(12, Math.abs(dx) * 0.18),
    radiusY = Math.min(16, Math.abs(dy) * 0.18);
  const a = x1 + dx * 0.18,
    b = x2 - dx * 0.18;
  return `M ${x1},${y1} L ${a - radiusX * direction},${y1} Q ${a},${y1} ${a + radiusX * direction},${y1 + radiusY * sy} L ${b - radiusX * direction},${y2 - radiusY * sy} Q ${b},${y2} ${b + radiusX * direction},${y2} L ${x2},${y2}`;
}
export function installMindnodeBranches(map: any) {
  const layout = map.renderer.layout;
  layout.cubicBezierPath = mindnodeBranchPath;
  layout.quadraticCurvePath = mindnodeBranchPath;
  const original = layout.setLineStyle.bind(layout);
  layout.setLineStyle = (style: any, line: any, path: string, child: any) => {
    original(style, line, path, child);
    line.stroke({
      width: child?.layerIndex === 1 ? 5 : child?.layerIndex === 2 ? 3.6 : 3,
    });
    line.attr({ "stroke-linecap": "round", "stroke-linejoin": "round" });
  };
}
