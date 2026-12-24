//! The window's words, in English and French.
use crate::stop::Stop;

macro_rules! texts {
    ($($key:ident $en:literal $fr:literal)*) => {
        pub struct Texts { $(pub $key: &'static str,)* }
        pub static EN: Texts = Texts { $($key: $en,)* };
        pub static FR: Texts = Texts { $($key: $fr,)* };
        impl Texts {
            fn find(&self, key: &str) -> Option<&'static str> {
                match key { $(stringify!($key) => Some(self.$key),)* _ => None }
            }
        }
    };
}

texts! {
    name "English" "Français"
    title "iOS 26 for Pixel 8" "iOS 26 pour Pixel 8"
    back "Back" "Retour"
    next "Continue" "Continuer"
    quit "Quit" "Quitter"
    stop "Stop" "Arrêter"
    retry "Try again" "Réessayer"
    browse "Choose…" "Choisir…"
    no "Cancel" "Annuler"
    search "Search" "Rechercher"

    s_welcome "Welcome" "Bienvenue"
    s_files "Files" "Fichiers"
    s_language "Language" "Langue"
    s_phone "Phone" "Téléphone"
    s_prepare "Preparation" "Préparation"
    s_install "Installation" "Installation"
    s_done "Finished" "Terminé"

    h_welcome "Install iOS 26 on your Pixel 8" "Installez iOS 26 sur votre Pixel 8"
    welcome "This is an experimental port of iOS 26.6.2. Before you start:" "Il s’agit d’un portage expérimental d’iOS 26.6.2. Avant de commencer :"
    w1 "Everything on the phone is erased" "Tout le contenu du téléphone est effacé"
    w1_more "Back up your photos and accounts first." "Sauvegardez d’abord vos photos et vos comptes."
    w2 "No calls, no mobile data" "Pas d’appels ni de données mobiles"
    w2_more "Wi-Fi works, but don’t make it your only phone." "Le Wi-Fi fonctionne, mais n’en faites pas votre seul téléphone."
    w3 "Never lock the bootloader" "Ne verrouillez jamais le bootloader"
    w3_more "With iOS installed, the phone might not start again. Reinstall Android first." "Avec iOS, le téléphone risquerait de ne plus démarrer. Réinstallez d’abord Android."
    w4 "Pixel 8 only" "Pixel 8 uniquement"
    w4_more "Not the 8a or the 8 Pro. Tested on the 128 GB model." "Pas le 8a ni le 8 Pro. Testé sur le modèle 128 Go."
    agree "I understand, and my data is backed up" "J’ai compris et mes données sont sauvegardées"

    h_files "Choose your files" "Choisissez vos fichiers"
    files "They come directly from Apple and Google." "Ils viennent directement de chez Apple et Google."
    ios "iOS 26.6.2" "iOS 26.6.2"
    ios_web "Download from Apple" "Télécharger chez Apple"
    ios_size "10 GB" "10 Go"
    ios_file "Use my IPSW" "Utiliser mon IPSW"
    ios_which "iPhone 15 Pro, build 23G90" "iPhone 15 Pro, version 23G90"
    fac "Pixel 8 firmware" "Firmware du Pixel 8"
    fac_web "Download from Google" "Télécharger chez Google"
    fac_size "450 MB" "450 Mo"
    fac_file "Use my factory image" "Utiliser mon image d’usine"
    fac_which "shiba, build CP3A.261005.005" "shiba, version CP3A.261005.005"
    folder "Work folder" "Dossier de travail"
    free "{free} GB free, {need} GB needed" "{free} Go libres, {need} Go nécessaires"
    not_chosen "No file chosen" "Aucun fichier choisi"

    h_language "Choose the language of iOS" "Choisissez la langue d’iOS"
    language "You can change it later in Settings." "Vous pourrez la changer dans Réglages."
    os_language "Language" "Langue"
    region "Region" "Région"
    zone "Time zone: {zone}, as on this computer" "Fuseau horaire : {zone}, comme sur cet ordinateur"

    h_phone "Connect your Pixel 8" "Connectez votre Pixel 8"
    phone1 "Turn the phone off." "Éteignez le téléphone."
    phone2 "Hold Volume down and Power until the fastboot menu appears." "Maintenez Volume bas et Marche jusqu’au menu fastboot."
    phone3 "Plug it into this computer with a USB cable." "Branchez-le à cet ordinateur avec un câble USB."
    waiting "Looking for the phone…" "Recherche du téléphone…"
    found "Pixel 8 connected" "Pixel 8 connecté"
    found_more "{size} GB available for iOS" "{size} Go disponibles pour iOS"
    locked "The bootloader is locked" "Le bootloader est verrouillé"
    unlock_how "First, in Android, turn on Settings > System > Developer options > OEM unlocking. No Developer options? Tap the build number 7 times in About phone. Then come back to the fastboot menu." "Dans Android, activez d’abord Paramètres > Système > Options pour les développeurs > Déverrouillage OEM. Ces options n’apparaissent pas ? Touchez 7 fois le numéro de build dans À propos du téléphone. Revenez ensuite au menu fastboot."
    unlock "Unlock" "Déverrouiller"
    unlock_sure "Unlock the bootloader?" "Déverrouiller le bootloader ?"
    unlock_sure_more "This erases everything on the phone. You then confirm on the phone, with its buttons." "Tout le contenu du téléphone sera effacé. Vous confirmerez ensuite sur le téléphone, avec ses boutons."
    unlock_wait "Confirm on the phone: Volume to choose, Power to accept." "Confirmez sur le téléphone : Volume pour choisir, Marche pour valider."
    windows_driver "Still not found? Install Google’s USB driver, then plug the phone in again." "Toujours rien ? Installez le pilote USB de Google, puis rebranchez le téléphone."
    driver_link "Get the driver" "Obtenir le pilote"
    linux_rules "Still not found? Install the package android-sdk-platform-tools-common or android-udev, then plug the phone in again." "Toujours rien ? Installez le paquet android-sdk-platform-tools-common ou android-udev, puis rebranchez le téléphone."

    h_prepare "Preparing iOS" "Préparation d’iOS"
    prepare "This takes 10 to 40 minutes. The phone has not been changed yet." "Comptez 10 à 40 minutes. Le téléphone n’est pas encore modifié."
    p_parts "Get the kernel and drivers" "Récupérer le noyau et les pilotes"
    p_ios "Check the iOS version" "Vérifier la version d’iOS"
    p_devicetree "Read the iPhone’s description" "Lire la description de l’iPhone"
    p_app "Get Safari’s files" "Récupérer les fichiers de Safari"
    p_firmware "Get the Pixel 8 firmware" "Récupérer le firmware du Pixel 8"
    p_system_files "Get iOS" "Récupérer iOS"
    p_libraries "Get the iOS libraries" "Récupérer les bibliothèques d’iOS"
    p_cache "Adapt the libraries to the Pixel 8" "Adapter les bibliothèques au Pixel 8"
    p_system "Build the system" "Créer le système"
    p_boot "Build the boot image" "Créer l’image de démarrage"
    left "about {min} min left for this step" "encore {min} min environ pour cette étape"
    stop_sure "Stop the preparation?" "Arrêter la préparation ?"
    stop_sure_more "What is done is kept. You can continue later." "Le travail déjà fait est conservé. Vous pourrez reprendre plus tard."

    h_install "Ready to install" "Prêt à installer"
    ready "iOS is ready. This last step erases the phone and takes a few minutes." "iOS est prêt. Cette dernière étape efface le téléphone et dure quelques minutes."
    install "Erase and install" "Effacer et installer"
    sure "Erase this Pixel 8?" "Effacer ce Pixel 8 ?"
    sure_more "All its data will be lost and iOS 26 will be installed. This cannot be undone." "Toutes ses données seront perdues et iOS 26 sera installé. Cette action est irréversible."
    h_installing "Installing iOS" "Installation d’iOS"
    installing "Keep the phone plugged in and this computer on." "Laissez le téléphone branché et l’ordinateur allumé."
    no_flash_stop "Installation in progress: please wait until it finishes." "Installation en cours : attendez qu’elle se termine."

    h_done "iOS is installed" "iOS est installé"
    done "Your Pixel 8 is starting." "Votre Pixel 8 démarre."
    d1 "The first start is slow" "Le premier démarrage est lent"
    d1_more "Leave the phone alone for a few minutes." "Laissez le téléphone tranquille quelques minutes."
    d2 "Keep this phone’s SSH key" "Gardez la clé SSH de ce téléphone"
    d2_more "It is the only way in from a computer: {folder}" "C’est le seul accès depuis un ordinateur : {folder}"
    d3 "Going back to Android" "Revenir à Android"
    d3_more "Flash Google’s factory image. Don’t lock the bootloader before that." "Installez l’image d’usine de Google. Ne verrouillez pas le bootloader avant."
    tidy "Delete temporary files ({size} GB)" "Supprimer les fichiers temporaires ({size} Go)"
    tidied "Temporary files deleted" "Fichiers temporaires supprimés"

    failed "Something went wrong" "Un problème est survenu"
    stopped "Stopped" "Arrêté"
    stopped_more "Press Try again to continue where it stopped." "Appuyez sur Réessayer pour reprendre là où vous en étiez."

    e_other "{why}" "{why}"
    e_net "No connection to {host}. Check your internet access and try again. ({why})" "Connexion à {host} impossible. Vérifiez votre accès à Internet et réessayez. ({why})"
    e_room "The work folder needs {need} GB more, but only {free} GB are free." "Il manque de la place dans le dossier de travail : {need} Go nécessaires, {free} Go libres."
    e_path "The path of the work folder is too long. Choose a shorter one." "Le chemin du dossier de travail est trop long. Choisissez-en un plus court."
    e_update "This program is too old for the current version of the port. Download the new one:" "Cette appli est trop ancienne pour la version actuelle du portage. Téléchargez la nouvelle :"
    e_ipsw "This IPSW is iOS {version} ({build}) for {models}. You need iOS 26.6.2 (23G90) for iPhone 15 Pro (iPhone16,1)." "Cet IPSW contient iOS {version} ({build}) pour {models}. Il faut iOS 26.6.2 (23G90) pour iPhone 15 Pro (iPhone16,1)."
    e_not_factory "This file is not a Google factory image." "Ce fichier n’est pas une image d’usine de Google."
    e_factory "This factory image is {have}. You need shiba {need}." "Cette image d’usine est {have}. Il faut shiba {need}."
    e_many "Several phones are in fastboot. Leave only the Pixel 8 plugged in." "Plusieurs téléphones sont en mode fastboot. Ne laissez que le Pixel 8 branché."
    e_model "This phone is not a Pixel 8 (it says “{product}”). It has not been changed." "Ce téléphone n’est pas un Pixel 8 (il répond « {product} »). Il n’a pas été modifié."
    e_access "The phone is there, but this computer cannot use it." "Le téléphone est branché, mais cet ordinateur ne peut pas l’utiliser."
    e_size "The phone does not say how much storage it has. Restart the fastboot menu." "Le téléphone n’indique pas sa capacité. Relancez le menu fastboot."
    e_silent "The phone does not answer. Unplug it, plug it in again and restart the fastboot menu." "Le téléphone ne répond pas. Débranchez-le, rebranchez-le et relancez le menu fastboot."
    e_locked "The bootloader is locked." "Le bootloader est verrouillé."
    e_other_size "iOS was prepared for a phone with a different storage size." "iOS a été préparé pour un téléphone d’une autre capacité."
    e_write "The phone refused to write {partition}: {why}" "Le téléphone a refusé d’écrire {partition} : {why}"
    e_gone "The phone is no longer in fastboot. Restart the fastboot menu and try again." "Le téléphone n’est plus en mode fastboot. Relancez le menu fastboot et réessayez."
}

/// {names} replaced by their values
pub fn fill(text: &str, values: &[(&str, String)]) -> String {
    values.iter().fold(text.to_string(), |t, (k, v)| t.replace(&format!("{{{k}}}"), v))
}

impl Texts {
    pub fn code(&self) -> &'static str {
        if std::ptr::eq(self, &FR) { "fr" } else { "en" }
    }
    pub fn of(locale: &str) -> &'static Texts {
        if locale.starts_with("fr") { &FR } else { &EN }
    }
    pub fn stop(&self, s: &Stop) -> String {
        fill(self.find(s.key).unwrap_or("{why}"), &s.values)
    }
    pub fn step(&self, step: &str) -> &'static str {
        self.find(&format!("p_{}", step.replace(' ', "_"))).unwrap_or("")
    }
}

#[test]
fn whole() {
    for s in crate::engine::STEPS {
        assert!(!EN.step(s).is_empty(), "{s}");
    }
    // every key a Stop is made with has its text
    for file in [include_str!("engine.rs"), include_str!("kit.rs"), include_str!("firmware.rs"), include_str!("fastboot.rs"), include_str!("source.rs"), include_str!("stop.rs"), include_str!("gui.rs")] {
        for part in file.split("Stop::new(\"").skip(1) {
            let key = part.split('"').next().unwrap();
            assert!(key == "cancelled" || EN.find(key).is_some() && FR.find(key).is_some(), "{key}");
        }
    }
    let holes = |t: &str| { let mut v: Vec<String> = t.split('{').skip(1).map(|p| p.split('}').next().unwrap().into()).collect(); v.sort(); v };
    assert_eq!(holes(EN.e_ipsw), holes(FR.e_ipsw));
}
