use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // `pixelplein-server health` asks a running server whether it is
    // healthy, for the container's health check.
    if std::env::args().nth(1).as_deref() == Some("health") {
        let addr = pixelplein_server::listen_addr()?;
        return match pixelplein_server::check_health(addr).await {
            Ok(()) => {
                println!("ok");
                Ok(())
            }
            Err(err) => {
                eprintln!("{err}");
                std::process::exit(1);
            }
        };
    }

    // `pixelplein-server beheerder NAAM` makes an account a beheerder,
    // `pixelplein-server beheerder NAAM weg` a player again.
    if std::env::args().nth(1).as_deref() == Some("beheerder") {
        return set_admin().await;
    }

    // `pixelplein-server logboek [AANTAL]` prints the newest lines of the
    // moderation log.
    if std::env::args().nth(1).as_deref() == Some("logboek") {
        return print_log().await;
    }

    // `pixelplein-server flag [NAAM STAND]` toont de feature flags, of zet
    // er een; een draaiende server leest het binnen vijftien seconden.
    if std::env::args().nth(1).as_deref() == Some("flag") {
        return set_flag().await;
    }

    // `pixelplein-server knopen NAAM AANTAL` gives an account Knopen.
    if std::env::args().nth(1).as_deref() == Some("knopen") {
        return grant_knopen().await;
    }

    // `pixelplein-server backup MAP [AANTAL] [SOORT]` copies the database
    // into MAP and keeps the newest AANTAL copies of that SOORT.
    if std::env::args().nth(1).as_deref() == Some("backup") {
        return make_backup().await;
    }

    // `pixelplein-server controleer BESTAND` checks a backup before it is
    // put back (deploy/terugzetten.sh).
    if std::env::args().nth(1).as_deref() == Some("controleer") {
        return check_backup().await;
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let addr = pixelplein_server::listen_addr()?;
    let listener = TcpListener::bind(addr).await?;
    tracing::info!(
        "Pixelplein-server v{} luistert op http://{}",
        env!("CARGO_PKG_VERSION"),
        listener.local_addr()?
    );

    let web_dir = pixelplein_server::web_dir();
    if web_dir.join("index.html").is_file() {
        tracing::info!("browserclient uit {}", web_dir.display());
    } else {
        tracing::warn!(
            "geen browserclient in {}; bouw hem met `trunk build --release`",
            web_dir.display()
        );
    }
    let db_url = pixelplein_server::db_url();
    let db = pixelplein_server::Db::open(&db_url).await?;
    tracing::info!("database {db_url}");
    match db.forget_expired().await {
        Ok(0) => {}
        Ok(n) => tracing::info!("{n} verlopen sessies opgeruimd"),
        Err(err) => tracing::warn!(%err, "verlopen sessies opruimen mislukt"),
    }
    let filter = pixelplein_server::filter::WordFilter::from_env()?;
    tracing::info!("woordfilter met {} woorden", filter.len());
    let config = pixelplein_server::ServerConfig::from_env();
    if let Err(err) = pixelplein_server::filterbeheer::herlaad(&db, &filter).await {
        tracing::warn!(%err, "aanpassingen van het woordfilter laden mislukt");
    }
    let state = pixelplein_server::AppState::new(config, db.clone()).with_filter(filter);
    state.flags.laad(&db).await?;
    state.flags.herlaad_vanzelf(db.clone());
    pixelplein_server::serve(listener, state, &web_dir).await?;
    db.close().await;
    tracing::info!("Pixelplein-server gestopt");
    Ok(())
}

async fn set_admin() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(2);
    let Some(name) = args.next() else {
        eprintln!("gebruik: pixelplein-server beheerder NAAM [weg]");
        std::process::exit(2);
    };
    let admin = args.next().as_deref() != Some("weg");
    let db = pixelplein_server::Db::open(&pixelplein_server::db_url()).await?;
    let found = db.set_admin(&name, admin).await?;
    db.close().await;
    match (found, admin) {
        (Some(_), true) => println!("{name} is nu beheerder."),
        (Some(_), false) => println!("{name} is geen beheerder meer."),
        (None, _) => {
            eprintln!("Er is geen account dat {name} heet.");
            std::process::exit(1);
        }
    }
    Ok(())
}

async fn set_flag() -> Result<(), Box<dyn std::error::Error>> {
    use pixelplein_protocol::{Flag, FlagStand};
    let mut args = std::env::args().skip(2);
    let db = pixelplein_server::Db::open(&pixelplein_server::db_url()).await?;
    let flags = pixelplein_server::flags::Flags::default();
    match (args.next(), args.next()) {
        (None, _) => {
            flags.laad(&db).await?;
            for info in flags.standen().lijst().flags {
                println!(
                    "{:<22}{:<12}{}",
                    info.flag,
                    info.stand.key(),
                    info.omschrijving
                );
            }
        }
        (Some(naam), Some(stand)) => {
            let (Some(flag), Some(stand)) = (Flag::uit_key(&naam), FlagStand::uit_key(&stand))
            else {
                eprintln!("gebruik: pixelplein-server flag [NAAM aan|uit|beheerders]");
                std::process::exit(2);
            };
            flags.zet(&db, flag, stand, None).await?;
            println!("{} staat nu: {}.", flag.key(), stand.key());
        }
        (Some(_), None) => {
            eprintln!("gebruik: pixelplein-server flag [NAAM aan|uit|beheerders]");
            std::process::exit(2);
        }
    }
    db.close().await;
    Ok(())
}

async fn print_log() -> Result<(), Box<dyn std::error::Error>> {
    let count = std::env::args()
        .nth(2)
        .and_then(|n| n.parse().ok())
        .unwrap_or(50);
    let db = pixelplein_server::Db::open(&pixelplein_server::db_url()).await?;
    let lines = db.moderation_log(count).await?;
    db.close().await;
    for line in lines.iter().rev() {
        println!("{}", pixelplein_server::moderatie::log_line(line));
    }
    Ok(())
}

async fn grant_knopen() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(2);
    let (Some(name), Some(Ok(amount))) = (args.next(), args.next().map(|a| a.parse::<u32>()))
    else {
        eprintln!("gebruik: pixelplein-server knopen NAAM AANTAL");
        std::process::exit(2);
    };
    let db = pixelplein_server::Db::open(&pixelplein_server::db_url()).await?;
    let balance = db.grant_knopen(&name, amount).await?;
    db.close().await;
    match balance {
        Some(balance) => println!("{name} heeft nu {balance} Knopen."),
        None => {
            eprintln!("Er is geen account dat {name} heet.");
            std::process::exit(1);
        }
    }
    Ok(())
}

async fn make_backup() -> Result<(), Box<dyn std::error::Error>> {
    use pixelplein_server::backup;
    let mut args = std::env::args().skip(2);
    let Some(dir) = args.next() else {
        eprintln!("gebruik: pixelplein-server backup MAP [AANTAL] [SOORT]");
        std::process::exit(2);
    };
    let keep = match args.next().map(|a| a.parse::<usize>()) {
        None => backup::DEFAULT_KEEP,
        Some(Ok(n)) if n > 0 => n,
        Some(_) => {
            eprintln!("AANTAL moet een getal groter dan 0 zijn.");
            std::process::exit(2);
        }
    };
    let kind = args
        .next()
        .unwrap_or_else(|| backup::DEFAULT_KIND.to_owned());
    let made = backup::make(
        &pixelplein_server::db_url(),
        std::path::Path::new(&dir),
        &kind,
        keep,
        std::time::SystemTime::now(),
    )
    .await;
    match made {
        Ok(made) => {
            println!(
                "Back-up gemaakt: {} ({} kB)",
                made.path.display(),
                made.bytes.div_ceil(1024)
            );
            for old in made.removed {
                println!("Weggegooid: {}", old.display());
            }
            Ok(())
        }
        Err(err) => {
            eprintln!("Back-up mislukt: {err}");
            std::process::exit(1);
        }
    }
}

async fn check_backup() -> Result<(), Box<dyn std::error::Error>> {
    let Some(file) = std::env::args().nth(2) else {
        eprintln!("gebruik: pixelplein-server controleer BESTAND");
        std::process::exit(2);
    };
    match pixelplein_server::backup::check(std::path::Path::new(&file)).await {
        Ok(found) => {
            println!(
                "In orde: {} accounts en {} plekken.",
                found.users, found.rooms
            );
            Ok(())
        }
        Err(err) => {
            eprintln!("Niet in orde: {err}");
            std::process::exit(1);
        }
    }
}
