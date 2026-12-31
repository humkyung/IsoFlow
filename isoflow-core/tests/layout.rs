use isoflow_core::{
    parse,
    render::{render, render_pages},
};
fn chain(lengths: &[usize]) -> String {
    let mut s = String::from("UNITS-BORE INCH\nUNITS-CO-ORDS MM\nPIPELINE-REFERENCE PAGING\n");
    let mut x = 0;
    for &len in lengths {
        s.push_str(&format!(
            "PIPE\n END-POINT {x} 0 0 6\n END-POINT {} 0 0 6\n",
            x + len
        ));
        x += len;
    }
    s
}
#[test]
fn cuts_remain_real_across_sheets() {
    let p = parse(&chain(&[1000; 45])).unwrap();
    let d = render_pages(&p[0]).unwrap();
    assert_eq!(d.len(), 3);
    assert!(render(&p[0]).is_err());
    assert!(d[0].svg.contains("M01  /  TO SHEET 02"));
    assert!(d[1].svg.contains("M01  /  TO SHEET 01"));
    assert!(d[1].svg.contains("M02  /  TO SHEET 03"));
    assert!(d[2].svg.contains("M02  /  TO SHEET 02"));
    assert_eq!(
        d.iter()
            .map(|p| p.svg.matches("id='record-").count())
            .sum::<usize>(),
        45
    );
    // Every piece keeps its number in the cut list of its own sheet and beside the pipe.
    for n in 1..=45 {
        let tag = format!(">&lt;{n}&gt;</text>");
        let found: Vec<_> = d.iter().map(|p| p.svg.matches(&tag).count()).collect();
        assert_eq!(
            found.iter().filter(|c| **c > 0).count(),
            1,
            "{n}: {found:?}"
        );
        assert_eq!(found.iter().sum::<usize>(), 2, "{n}: {found:?}");
    }
}
#[test]
fn long_and_short_remain_connected() {
    let p = parse(&chain(&[20000, 50])).unwrap();
    let drawing = render(&p[0]).unwrap();
    let segments: Vec<Vec<f64>> = drawing
        .svg
        .lines()
        .filter(|s| s.contains("stroke-width='0.551'"))
        .map(|s| {
            s.split("points='")
                .nth(1)
                .unwrap()
                .split('\'')
                .next()
                .unwrap()
                .split([' ', ','])
                .map(|n| n.parse().unwrap())
                .collect()
        })
        .collect();
    assert_eq!(segments.len(), 2);
    assert_eq!(segments[0][2..], segments[1][..2]);
    let length = |a: &[f64]| (a[0] - a[2]).hypot(a[1] - a[3]);
    assert!(length(&segments[1]) > 9.);
    assert!(length(&segments[0]) > length(&segments[1]));
    for value in [20000, 50, 20050] {
        assert!(drawing.svg.contains(&format!(">{value}</text>")))
    }
    assert_eq!(drawing.conflicts, 0);
}
#[test]
fn crowded_run_keeps_callouts() {
    let p = parse(&chain(&[90, 90, 10000, 45, 90, 110])).unwrap();
    let d = render(&p[0]).unwrap();
    for n in 1..=6 {
        assert_eq!(d.svg.matches(&format!(">&lt;{n}&gt;</text>")).count(), 2)
    }
    assert_eq!(d.conflicts, 0);
    assert!(!d.svg.contains("NaN"));
}
#[test]
fn a_small_branch_is_not_divided_between_sheets() {
    // A header long enough for several sheets, with a drain of pipe, flange and valve on every pipe.
    let mut s = String::from("UNITS-BORE INCH\nUNITS-CO-ORDS MM\nPIPELINE-REFERENCE L1\n");
    for i in 0..30 {
        let (a, b, x) = (i * 1000, i * 1000 + 1000, i * 1000 + 500);
        s += &format!(
            "PIPE\n  END-POINT {a} 0 0 6\n  END-POINT {b} 0 0 6\n\
             OLET\n  CENTRE-POINT {x} 0 0 6\n  BRANCH1-POINT {x} 0 -100 1\n  SKEY WTBW\n\
             PIPE\n  END-POINT {x} 0 -100 1\n  END-POINT {x} 0 -222 1\n\
             FLANGE\n  END-POINT {x} 0 -222 1\n  END-POINT {x} 0 -280 1\n  SKEY FLWN\n\
             VALVE\n  END-POINT {x} 0 -280 1\n  END-POINT {x} 0 -480 1\n  SKEY VTFL\n"
        );
    }
    let sheets = render_pages(&parse(&s).unwrap()[0]).unwrap();
    assert!(sheets.len() > 2);
    let shown = |t: &str| -> usize {
        sheets
            .iter()
            .map(|d| d.svg.matches(&format!(">{t}</text>")).count())
            .sum()
    };
    // Header to valve centre, wherever the header is divided.
    assert_eq!(shown("380"), 30);
}
