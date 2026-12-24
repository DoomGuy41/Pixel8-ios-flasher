"""The window's words, English and French."""
EN = dict(
    name='English', tool_language='Program language',
    title='iOS 26 for the Pixel 8', back='Back', next='Continue', quit='Quit', cancel='Stop', retry='Try again', browse='Choose…', yes='Yes', no='No',
    s_welcome='Before you start', s_files='Files', s_language='Language of iOS', s_phone='Your phone', s_prepare='Preparation', s_install='Installation', s_done='Done',
    welcome='This installs iOS 26.6.2 on a Google Pixel 8. It is an experiment, not a finished product.',
    warn1='Everything on the phone is erased: photos, apps, accounts. Save what matters first.',
    warn2='No calls and no mobile data. It cannot be a daily phone.',
    warn3='Never lock the bootloader while iOS is installed: the phone might not start again. To go back to Android, flash Google’s image first.',
    warn4='Only the Pixel 8 (“shiba”) is supported, not the 8a or the 8 Pro. Only the 128 GB model has been tried.',
    no_kit='This build is a preview: it does not hold the compiled parts of iOS’ port, so it cannot install anything. It stops here, before it touches a phone.',
    agree='I understand, and I have saved what matters',
    files='Apple’s and Google’s files are not part of this program. It can fetch what it needs from them, or use files you already have.',
    ios='iOS', ios_web='Download from Apple (about 10 GB)', ios_file='Use my IPSW: iPhone 15 Pro, iOS 26.6.2 (23G90)',
    fac='Pixel 8 firmware', fac_web='Download from Google (about 450 MB)', fac_file='Use my factory image: shiba, CP3A.261005.005',
    folder='Work folder', free='{free} GB free, {need} GB needed', files_missing='Choose the file first.',
    language='iOS starts in this language. It can be changed later in Settings.', os_language='Language', region='Region', zone='Time zone: {zone}, as on this computer.',
    phone='Connect the phone to this computer and start it in fastboot: turn it off, then hold volume down and power until the menu shows.',
    waiting='Waiting for the phone…', tools='Getting Google’s fastboot…', found='Pixel 8 found, {size} GB of storage for iOS', locked='Its bootloader is locked.',
    unlock_how='In Android, first allow it: Settings, About phone, tap the build number 7 times, then System, Developer options, OEM unlocking. Then start fastboot again.',
    unlock='Unlock the bootloader', unlock_sure='Unlocking erases everything on the phone. The phone then asks you to confirm with its volume and power buttons. Unlock it?',
    unlock_wait='Answer on the phone: volume to choose, power to confirm.', windows_driver='Not found? On Windows, install <a href="https://developer.android.com/studio/run/win-usb">Google’s USB driver</a> (Device Manager, the phone, Update driver, choose its folder), then connect the phone again.',
    linux_rules='Not found? On Linux, the account may not be allowed to use the phone: install the package android-sdk-platform-tools-common (or android-udev).',
    prepare='The files are being prepared on this computer. Nothing is written to the phone yet. It takes 10 to 40 minutes.',
    p_ios='Reading the iOS version', p_devicetree='Reading the iPhone’s description', p_app='Fetching Safari’s part', p_firmware='Pixel 8 firmware',
    p_system_files='Fetching iOS', p_libraries='Fetching iOS’ libraries', p_cache='Adapting the libraries', p_system='Making the system image', p_boot='Making the boot image',
    ready='Everything is ready. The next step erases the phone and installs iOS.', install='Erase the phone and install iOS',
    sure='Everything on this Pixel 8 will be erased and iOS 26 installed. This cannot be undone. Go on?',
    installing='Installing. Do not unplug the phone or turn off this computer.', restarting='Restarting the phone…',
    done='iOS is installed. The phone is starting.', done1='The first start is slow: leave the phone alone for a few minutes.',
    done2='This phone’s SSH key is in {folder}. Keep it: it is the only way in from a computer.',
    done3='To go back to Android: flash Google’s factory image. Do not lock the bootloader before that.', tidy='Delete the temporary files ({size} GB)',
    e_room='{need} GB of free space are needed in the work folder, there are {free}.', e_path='The path of the work folder is too long.',
    e_ipsw='This IPSW is iOS {version} ({build}) for {models}. The one needed is iOS 26.6.2 (23G90) for the iPhone 15 Pro (iPhone16,1).',
    e_not_factory='This is not one of Google’s factory images.', e_factory='The factory image needed is shiba {need}, this one is {have}.', e_other='{why}',
    e_many='More than one phone is in fastboot: leave only the Pixel 8 connected.', e_model='This phone is “{product}”, not a Pixel 8 (“shiba”). Nothing was written to it.',
    e_size='The phone does not say how much storage it has.', e_silent='The phone does not answer.', e_locked='The bootloader is locked.',
    e_other_size='These images were made for a phone with another amount of storage.', e_write='Writing {partition} failed: {why}', e_gone='The phone is not in fastboot any more.',
    failed='It stopped', failed_why='It stopped: {why}', log='Details', stop_sure='Stop now? What is done is kept for the next time.', no_flash_stop='The phone is being written: wait for the end.')
FR = dict(
    name='Français', tool_language='Langue du programme',
    title='iOS 26 pour le Pixel 8', back='Retour', next='Continuer', quit='Quitter', cancel='Arrêter', retry='Réessayer', browse='Choisir…', yes='Oui', no='Non',
    s_welcome='Avant de commencer', s_files='Fichiers', s_language='Langue d’iOS', s_phone='Ton téléphone', s_prepare='Préparation', s_install='Installation', s_done='Terminé',
    welcome='Ce programme installe iOS 26.6.2 sur un Google Pixel 8. C’est une expérience, pas un produit fini.',
    warn1='Tout le contenu du téléphone est effacé : photos, applis, comptes. Sauvegarde d’abord ce qui compte.',
    warn2='Pas d’appels ni de données mobiles. Il ne peut pas servir de téléphone principal.',
    warn3='Ne verrouille jamais le chargeur de démarrage tant qu’iOS est installé : le téléphone pourrait ne plus démarrer. Pour revenir à Android, réinstalle d’abord l’image de Google.',
    warn4='Seul le Pixel 8 (« shiba ») est pris en charge, pas le 8a ni le 8 Pro. Seul le modèle 128 Go a été essayé.',
    no_kit='Cette version est un aperçu : elle ne contient pas les parties compilées du portage, donc elle ne peut rien installer. Elle s’arrête ici, avant de toucher à un téléphone.',
    agree='J’ai compris, et j’ai sauvegardé ce qui compte',
    files='Les fichiers d’Apple et de Google ne sont pas dans ce programme. Il peut récupérer chez eux ce qu’il lui faut, ou utiliser les fichiers que tu as déjà.',
    ios='iOS', ios_web='Télécharger chez Apple (environ 10 Go)', ios_file='Utiliser mon IPSW : iPhone 15 Pro, iOS 26.6.2 (23G90)',
    fac='Micrologiciels du Pixel 8', fac_web='Télécharger chez Google (environ 450 Mo)', fac_file='Utiliser mon image d’usine : shiba, CP3A.261005.005',
    folder='Dossier de travail', free='{free} Go libres, {need} Go nécessaires', files_missing='Choisis d’abord le fichier.',
    language='iOS démarre dans cette langue. Elle peut être changée ensuite dans les Réglages.', os_language='Langue', region='Région', zone='Fuseau horaire : {zone}, comme sur cet ordinateur.',
    phone='Branche le téléphone à cet ordinateur et démarre-le en mode fastboot : éteins-le, puis maintiens volume bas et marche jusqu’à l’apparition du menu.',
    waiting='En attente du téléphone…', tools='Récupération de fastboot chez Google…', found='Pixel 8 trouvé, {size} Go de stockage pour iOS', locked='Son chargeur de démarrage est verrouillé.',
    unlock_how='Autorise d’abord le déverrouillage dans Android : Paramètres, À propos du téléphone, 7 appuis sur le numéro de build, puis Système, Options pour les développeurs, Déverrouillage OEM. Ensuite, relance le mode fastboot.',
    unlock='Déverrouiller le chargeur', unlock_sure='Le déverrouillage efface tout le contenu du téléphone. Le téléphone te demande ensuite de confirmer avec ses boutons volume et marche. Déverrouiller ?',
    unlock_wait='Réponds sur le téléphone : volume pour choisir, marche pour valider.', windows_driver='Pas trouvé ? Sous Windows, installe <a href="https://developer.android.com/studio/run/win-usb">le pilote USB de Google</a> (Gestionnaire de périphériques, le téléphone, Mettre à jour le pilote, choisis son dossier), puis rebranche le téléphone.',
    linux_rules='Pas trouvé ? Sous Linux, ton compte n’a peut-être pas le droit d’utiliser le téléphone : installe le paquet android-sdk-platform-tools-common (ou android-udev).',
    prepare='Les fichiers sont préparés sur cet ordinateur. Rien n’est encore écrit sur le téléphone. Compte 10 à 40 minutes.',
    p_ios='Lecture de la version d’iOS', p_devicetree='Lecture de la description de l’iPhone', p_app='Récupération de la partie Safari', p_firmware='Micrologiciels du Pixel 8',
    p_system_files='Récupération d’iOS', p_libraries='Récupération des bibliothèques d’iOS', p_cache='Adaptation des bibliothèques', p_system='Fabrication de l’image système', p_boot='Fabrication de l’image de démarrage',
    ready='Tout est prêt. L’étape suivante efface le téléphone et installe iOS.', install='Effacer le téléphone et installer iOS',
    sure='Tout le contenu de ce Pixel 8 va être effacé et iOS 26 installé. C’est irréversible. Continuer ?',
    installing='Installation en cours. Ne débranche pas le téléphone et n’éteins pas l’ordinateur.', restarting='Redémarrage du téléphone…',
    done='iOS est installé. Le téléphone démarre.', done1='Le premier démarrage est lent : laisse le téléphone tranquille quelques minutes.',
    done2='La clé SSH de ce téléphone est dans {folder}. Garde-la : c’est le seul accès depuis un ordinateur.',
    done3='Pour revenir à Android : réinstalle l’image d’usine de Google. Ne verrouille pas le chargeur avant.', tidy='Supprimer les fichiers temporaires ({size} Go)',
    e_room='Il faut {need} Go libres dans le dossier de travail, il y en a {free}.', e_path='Le chemin du dossier de travail est trop long.',
    e_ipsw='Cet IPSW est iOS {version} ({build}) pour {models}. Il faut iOS 26.6.2 (23G90) pour l’iPhone 15 Pro (iPhone16,1).',
    e_not_factory='Ce n’est pas une image d’usine de Google.', e_factory='Il faut l’image d’usine shiba {need}, celle-ci est {have}.', e_other='{why}',
    e_many='Plusieurs téléphones sont en mode fastboot : ne laisse que le Pixel 8 branché.', e_model='Ce téléphone est « {product} », pas un Pixel 8 (« shiba »). Rien n’y a été écrit.',
    e_size='Le téléphone n’indique pas sa capacité de stockage.', e_silent='Le téléphone ne répond pas.', e_locked='Le chargeur de démarrage est verrouillé.',
    e_other_size='Ces images ont été faites pour un téléphone d’une autre capacité.', e_write='L’écriture de {partition} a échoué : {why}', e_gone='Le téléphone n’est plus en mode fastboot.',
    failed='Ça s’est arrêté', failed_why='Ça s’est arrêté : {why}', log='Détails', stop_sure='Arrêter maintenant ? Ce qui est fait est gardé pour la prochaine fois.', no_flash_stop='Le téléphone est en cours d’écriture : attends la fin.')
assert EN.keys() == FR.keys()
LANGUAGES = {'en': EN, 'fr': FR}


class Said(Exception):
    """Something the user has to know: a key of the texts, and what goes into it"""
    def __init__(self, key, **values):
        self.key, self.values = key, values
        super().__init__(EN[key].format(**values))

    def text(self, t):
        return t[self.key].format(**self.values)
