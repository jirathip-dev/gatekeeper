use super::*;

#[test]
fn a_folder_is_named_by_its_segments_in_order() {
    let each = [
        ("join('apps', 'web')", true),
        ("'apps/web'", true),
        ("apps/web", true),
        ("\"apps\" + \"/web\" ", true),
        ("'apps\\\\web/src'", true),
        ("'appsweb'", false),
        ("'apps-web'", false),
        ("'apps/api'", false),
        ("'apps/web-next'", false),
        ("'my-apps/web'", false),
    ];
    for (code, want) in each {
        assert_eq!(names(code, "apps/web"), want, "{code}");
    }
    for (code, want) in [
        ("'apps'", true),
        ("'../apps/'", true),
        ("apps", false),
        ("'apps", false),
    ] {
        assert_eq!(names(code, "apps"), want, "{code}");
    }
}

#[test]
fn a_walker_is_a_whole_identifier() {
    for (code, want) in [
        ("fdir()", true),
        ("my_fdir()", false),
        ("$fdir()", false),
        ("globSync()", true),
        ("globalThis", false),
        ("run('git grep x')", true),
    ] {
        assert_eq!(walks(code), want, "{code}");
    }
}

#[test]
fn a_quoted_text_ends_at_its_own_quote() {
    let code = "a('b', \"c'd\")\nconst e = `f` + 'open\n'' + 'g'";
    let got: Vec<&str> = quoted(code).collect();
    assert_eq!(got, ["b", "c'd", "f", "", "g"]);
}
