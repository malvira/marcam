use marcam::exact::*;
fn main() {
 let f = std::path::PathBuf::from(std::env::args().nth(1).unwrap()); let dir = f.parent().unwrap().to_path_buf();
 let text = std::fs::read_to_string(&f).unwrap(); let libs = marcam::profiles::builtin_libraries();
 let job = if text.trim_start().starts_with('{') && !text.contains("\"setups\"") { marcam::Job::from_json(&text).unwrap() } else { marcam::project::jobs_from_any_with(&text, &libs, &|src| src.load(&dir).ok()).unwrap().remove(0).1 };
 let mesh = marcam::load_mesh(&job, &dir).unwrap(); let tps = marcam::plan_with_mesh(&job, mesh.as_ref()).unwrap();
 let segs = marcam::sim::segments(&tps); let sc = Scene::of(job.stock.radius, job.stock.length, &segs, &|t| marcam::left3d::solid(&job, t));
 println!("pieces {} nodes {} segs {} R {} L {}", sc.pieces.len(), sc.nodes.len(), segs.len(), sc.radius, sc.length);
 let grids: Vec<_> = [0.25f64, 0.35, 0.5, 0.8].iter().map(|&h| { let t = std::time::Instant::now(); let g = sc.grid(h); let full = g.first.iter().filter(|v| **v != u32::MAX).count(); println!("grid asked {h}: {:.3} mm, {} cells, {:.1}% known empty, {:?}", g.h, g.first.len(), 100.0 * full as f64 / g.first.len() as f64, t.elapsed()); g }).collect();
 let (r, l) = (sc.radius, sc.length);
 let mut sd = 12345u64; let mut rnd = || { sd = sd.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (sd >> 33) as f64 / (1u64 << 31) as f64 };
 for cut in [segs.len() as u32, segs.len() as u32 / 2, segs.len() as u32 / 5] {
  let eye = [-0.35 * l, -4.0 * r, 2.5 * r]; let n = 6000; let rays: Vec<_> = (0..n).map(|_| { let x = -0.5 * l + l * 0.55 * (rnd() - 0.1); let th = rnd() * 6.283; let rr = r * rnd().sqrt(); let tg = [x, rr * th.cos(), rr * th.sin()]; let d = [tg[0]-eye[0], tg[1]-eye[1], tg[2]-eye[2]]; let m = (d[0]*d[0]+d[1]*d[1]+d[2]*d[2]).sqrt(); [d[0]/m, d[1]/m, d[2]/m] }).collect();
  let t = std::time::Instant::now(); let base: Vec<_> = rays.iter().map(|&d| sc.cast(eye, d, cut)).collect(); let bt = t.elapsed(); let sum = |v: &Vec<Option<Hit>>| { let h: Vec<_> = v.iter().flatten().collect(); (h.iter().map(|h| h.steps as f64).sum::<f64>() / h.len().max(1) as f64, h.iter().map(|h| (h.tests[0] + h.tests[1]) as f64).sum::<f64>() / h.len().max(1) as f64, h.iter().map(|h| h.steps).max().unwrap_or(0)) };
  println!("cut {cut}: none: {bt:?} steps/tests/most {:?}", sum(&base));
  for g in &grids { let t = std::time::Instant::now(); let v: Vec<_> = rays.iter().map(|&d| sc.cast_through(Some(g), eye, d, cut)).collect(); let dt = t.elapsed(); let mut bad = 0; let mut far = 0.0f64; let mut miss = 0; for (a, b) in base.iter().zip(&v) { match (a, b) { (Some(a), Some(b)) => { let e = (a.t - b.t).abs(); far = far.max(e); if e > 1e-6 { bad += 1 } } (None, None) => {} _ => miss += 1 } } println!("  h {:.3}: {dt:?} steps/tests/most {:?}; differ {bad} (most {far:.2e}) hit/miss {miss}", g.h, sum(&v)); }
 } }
