// (Kiri:Moto set K8; Mar 2026-12-17: "are the setup tabs suppose to be visible some how? I don't
// see them") A setup's tabs drawn on the part: each one a small box where the engine places it,
// on the part's outline at its bottom, its width along the side, its height up from the bottom
// and a tool's width out from the side (what a cut-out leaves standing there). Shown whenever the
// last plan has the setup's tabs; while the setup's Tabs pane is open, brighter and seen through
// the part and the toolpaths.

/** The tab colours: as drawn, and while the Tabs pane is open. */
export const TAB_COLOR = 0xd81b9a;
export const TAB_COLOR_OPEN = 0xff4fd8;

/** Draws `tabs` (a plan result's `setup_tabs`: width, height, bottom, marks of at/along/out) into
 *  `group` (cleared first); `open`: the Tabs pane is open. How many boxes were drawn. */
export function drawSetupTabs(THREE, group, tabs, open, clear) {
  clear(group);
  if (!tabs?.marks?.length) return 0;
  const w = Math.max(0.2, tabs.width || 4), h = Math.max(0.2, tabs.height || 1);
  // (out from the side: about a tool's width, at least 1.5 mm, so a tab reads at any zoom)
  const d = Math.max(1.5, Math.min(4, 0.6 * w));
  for (const m of tabs.marks) {
    const geo = new THREE.BoxGeometry(w, d, h);
    const mat = new THREE.MeshStandardMaterial({ color: open ? TAB_COLOR_OPEN : TAB_COLOR, emissive: open ? TAB_COLOR_OPEN : TAB_COLOR, emissiveIntensity: open ? 0.6 : 0.3, roughness: 0.6, depthTest: !open, transparent: open, opacity: open ? 0.95 : 1 });
    const box = new THREE.Mesh(geo, mat);
    const edges = new THREE.LineSegments(new THREE.EdgesGeometry(geo), new THREE.LineBasicMaterial({ color: 0x3a0030, depthTest: !open }));
    const g = new THREE.Group();
    g.add(box, edges);
    // the box's X along the side, its Y out from it (its middle half its depth out), Z up
    const [ax, ay] = m.along, [ox, oy] = m.out;
    g.position.set(m.at[0] + ox * d * 0.5, m.at[1] + oy * d * 0.5, tabs.bottom + h / 2);
    g.rotation.z = Math.atan2(ay, ax);
    if (open) g.renderOrder = 10;
    for (const o of [box, edges]) o.renderOrder = open ? 10 : 0;
    g.userData.setupTab = true;
    group.add(g);
  }
  return tabs.marks.length;
}
