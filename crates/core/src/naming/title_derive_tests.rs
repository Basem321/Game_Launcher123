use super::*;

#[test]
fn release_tags_and_abbreviations_derive_expected_titles() {
    let cases = [
        (
            "sekiro",
            r"F:\Sekiro\Sekiro Shadows Die Twice",
            r"F:\Sekiro\Sekiro Shadows Die Twice\sekiro.exe",
            "Sekiro Shadows Die Twice",
        ),
        (
            "P4G",
            r"D:\Persona-4-Golden-Digital-Deluxe-Edition (2)\Persona 4 Golden",
            r"D:\Persona-4-Golden-Digital-Deluxe-Edition (2)\Persona 4 Golden\P4G.exe",
            "Persona 4 Golden",
        ),
        (
            "P5S",
            r"D:\Persona-5-Strikers\Persona-5-Strikers-Repacklab",
            r"D:\Persona-5-Strikers\Persona-5-Strikers-Repacklab\game.exe",
            "Persona 5 Strikers",
        ),
        (
            "LOP",
            r"K:\Lies-of-P\Lies-of-P\Lies of P",
            r"K:\Lies-of-P\Lies-of-P\Lies of P\LOP.exe",
            "Lies of P",
        ),
        (
            "dmc HD",
            r"F:\Devil-May-Cry-HD-Collection\Devil May Cry HD Collection",
            r"F:\Devil-May-Cry-HD-Collection\Devil May Cry HD Collection\dmcLauncher.exe",
            "Devil May Cry HD Collection",
        ),
        (
            "DMC 4 Special",
            r"F:\Devil-May-Cry-4-Special-Edition\Devil May Cry 4 Special Edition",
            r"F:\Devil-May-Cry-4-Special-Edition\Devil May Cry 4 Special Edition\DevilMayCry4SpecialEdition.exe",
            "Devil May Cry 4 Special Edition",
        ),
        (
            "ASBR",
            r"F:\jojo\JoJos.Bizarre.Adventure.All.Star.Battle.R.v2022.09.07.Incl.ALL.DLC\JoJos.Bizarre.Adventure.All.Star.Battle.R.v2022.09.07.Incl.ALL.DLC",
            r"F:\jojo\JoJos.Bizarre.Adventure.All.Star.Battle.R.v2022.09.07.Incl.ALL.DLC\JoJos.Bizarre.Adventure.All.Star.Battle.R.v2022.09.07.Incl.ALL.DLC\ASBR.exe",
            "JoJos Bizarre Adventure All Star Battle R",
        ),
        (
            "CarX",
            r"F:\CarX-Drift-Racing-Online\CarX.Drift.Racing.Online.v2.20.0.Moddable.Incl.ALL.DLC\CarX.Drift.Racing.Online.v2.20.0.Moddable.Incl.ALL.DLC",
            r"F:\CarX-Drift-Racing-Online\CarX.Drift.Racing.Online.v2.20.0.Moddable.Incl.ALL.DLC\CarX.Drift.Racing.Online.v2.20.0.Moddable.Incl.ALL.DLC\Drift Racing Online.exe",
            "CarX Drift Racing Online",
        ),
        (
            "Seven Days to End with You",
            r"E:\7.Days.to.End.with.You.v1.1.01\7.Days.to.End.with.You.v1.1.01",
            r"E:\7.Days.to.End.with.You.v1.1.01\Seven Days to End with You.exe",
            "7 Days to End with You",
        ),
    ];
    for (name, dir, exe, expected) in cases {
        assert_eq!(
            derive_title_from_folder(name, dir, exe, None).as_deref(),
            Some(expected),
            "failed for {name}"
        );
    }
    assert_eq!(
        clean_release_title("Persona-4-Golden-Digital-Deluxe-Edition (2)"),
        "Persona 4 Golden"
    );
    assert!(is_placeholder_appid_title("appid_17520"));
    assert!(!is_placeholder_appid_title("Synergy"));
}

#[test]
fn non_game_filter_hides_launchers_and_resolve_keeps_tlauncher() {
    assert!(is_excluded_non_game_app(
        "Epic Games Launcher",
        r"C:\Users\User\AppData\Local\Epic Games\Launcher\EpicGamesLauncher.exe",
        ""
    ));
    assert!(is_excluded_non_game_app(
        "EA",
        r"C:\Program Files\Electronic Arts\EA Desktop\EA Desktop\EALauncher.exe",
        r"C:\Program Files\Electronic Arts\EA Desktop\EA Desktop"
    ));
    assert!(is_excluded_non_game_app(
        "DaVinci Resolve",
        r"K:\davinci\Resolve.exe",
        r"K:\davinci"
    ));
    assert!(!is_excluded_non_game_app(
        "TLauncher",
        r"C:\Users\User\AppData\Roaming\.minecraft\TLauncher.exe",
        r"C:\Users\User\AppData\Roaming\.minecraft"
    ));
    assert!(!is_excluded_non_game_app(
        "Show in Folder",
        r"C:\Windows\explorer.exe",
        ""
    ));
}
