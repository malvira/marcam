//! C4-MEASURE-ONLY (never commit): dumps one operation's moves with the ball's clearance.
use crate::left3d::Near;
use crate::toolpath::Move;
use std::fmt::Write as _;

#[test]
fn c4_probe() {
    let Ok(file) = std::env::var("C4_PROJECT") else {
        return;
    };
    let out = std::env::var("C4_OUT").unwrap();
    let want: u32 = std::env::var("C4_OP").unwrap().parse().unwrap();
    let ball: f64 = std::env::var("C4_BALL").unwrap().parse().unwrap();
    let file = std::path::PathBuf::from(file);
    let d = file.parent().unwrap().to_path_buf();
    let text = std::fs::read_to_string(&file).unwrap();
    let libs = crate::profiles::builtin_libraries();
    let jobs = crate::project::jobs_from_any_with(&text, &libs, &|s| s.load(&d).ok()).unwrap();
    let (_, job) = &jobs[0];
    let mesh = crate::load_mesh(job, &d).unwrap().unwrap();
    let tps = crate::plan_with_mesh(job, Some(&mesh)).unwrap();
    let near = Near::new(&mesh, 1.0, ball + 3.0);
    let mut t = String::from("i,feed,x,ty,tz,ay,az,a,my,mz,clear,qx,qr,kind\n");
    for tp in &tps {
        for n in &tp.notes {
            eprintln!("note: {n}");
        }
        let kinds = crate::toolpath::pass_kinds(tp);
        let mut op = None;
        let mut a = 0.0;
        for (i, m) in tp.moves.iter().enumerate() {
            match m {
                Move::Operation { id, kind, .. } => {
                    eprintln!("op {id} {kind} at move {i}");
                    op = Some(*id);
                }
                Move::Pose { tip, axis, feed } if op == Some(want) => {
                    a = crate::kinematics::solve_a(*axis, a).unwrap();
                    let mm = crate::kinematics::to_machine(*tip, a);
                    let c = [0, 1, 2].map(|k| tip[k] + ball * axis[k]);
                    let (cl, q) = match near.nearest(c) {
                        Some((d, q, _)) => (d - ball, q),
                        None => (9.0, [0.0; 3]),
                    };
                    let _ = writeln!(
                        t,
                        "{i},{},{:.4},{:.4},{:.4},{:.5},{:.5},{:.3},{:.4},{:.4},{:.4},{:.3},{:.3},{}",
                        feed.unwrap_or(0.0),
                        tip[0], tip[1], tip[2], axis[1], axis[2], a, mm[1], mm[2], cl,
                        q[0], q[1].hypot(q[2]),
                        match kinds[i] { None => "r", Some(crate::toolpath::PassKind::FilletPencil) => "p", Some(_) => "w" }
                    );
                }
                Move::Cut { x, r, a: aa, .. } if op == Some(want) => {
                    let _ = writeln!(t, "{i},-1,{x:.4},0,{r:.4},0,1,{aa:.3},0,{r:.4},9,0,0,c");
                }
                _ => {}
            }
        }
    }
    std::fs::write(out, t).unwrap();
}
