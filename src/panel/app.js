// The page of the panel. All text goes in as text, never as HTML.
const words = {
  en: {
    enter: "Enter", hello: "Your server",
    enter_why: "Use your fingerprint, face or PIN on a device you have added.",
    lost: "I don't have my device", code: "Recovery code", use_code: "Enter with the code",
    code_why: "One of the ten codes you saved. Each works once.", back: "Back",
    not_ready: "No device can enter yet",
    not_ready_why: "On the server, run the command below. It gives a link that adds this device.",
    lost_all: "If you have no codes either, run this on the server:",
    add_first: "Add this device",
    add_first_why: "From now on you enter with its fingerprint, face or PIN. There is no password.",
    name: "Name of the device", my_phone: "My phone", my_computer: "My computer",
    add: "Add", codes_title: "Save these codes now",
    codes_why: "If you lose your devices, a code lets you in. Keep them away from this device, for example on paper. They are not shown again.",
    copy: "Copy", copied: "Copied", saved: "I have saved them",
    apps: "Your apps", no_apps: "No apps yet.",
    devices: "Devices that can enter", added: "Added", used: "last used", remove: "Remove",
    remove_sure: "Remove this device? Its open sessions are closed.",
    add_here: "Add this device too", add_other: "Add another device",
    other_why: "Point the camera of the other device here, or open the link on it. It works once, for 15 minutes. Do not send it to anyone.", new_codes: "New recovery codes",
    codes_left: "Recovery codes left:", new_codes_sure: "The codes you have stop working. Go on?",
    leave: "Leave", leave_all: "Close all sessions", security: "Entry",
    again: "Confirm that it is you, then try again.",
    e_link: "This link was used or is too old. Make another one on the server.",
    e_code: "That code is not right, or it was used.",
    e_device: "This device could not enter. Try again.",
    e_last_device: "It is the only device that can enter. Add another one first.",
    e_cancel: "It was cancelled, or this device has no passkey for this server.",
    e_known: "This device was already added.",
    e_no_passkey: "This browser cannot use passkeys.",
    e_failed: "Odiseus failed. The reason is in the server's log.",
    e_net: "The server does not answer.",
    e_busy: "Odiseus is already doing something. Wait for it to end.",
    all_good: "Everything is fine", some_bad: (n) => (n === 1 ? "One thing needs a look" : `${n} things need a look`),
    looking: "Looking at your server…", never: "I have not been able to look at your server yet",
    unsure: "I do not know how your server is now",
    look_failed: "The last look could not finish", looked: "Last look:", look: "Look again", details: "Details",
    server: "The server", caddy: "The entrance to the apps",
    kinds: {
      disk: ["the disk with your data is not connected", "Connect it and look again."],
      space: ["there is very little space left on the disk", "Delete something you do not need and look again."],
      update: ["an update was left halfway", "You can finish it, or go back."],
      name: ["its name or its certificate needs attention", "Odiseus tries again by itself. If it stays so, see Details."],
      copies: ["there is no recent backup", "Look below, under Backups."],
      outside: ["the access away from home needs attention", "Look below, under Away from home."],
      backup: ["a backup was cut and left the apps stopped", ""],
      port: ["another program uses a port that Odiseus needs", "Under Details you can see which one."],
      stopped: ["it is stopped", ""], silent: ["it is on, but it does not answer", ""],
      missing: ["a part of its setup is missing", ""], unfinished: ["its setup was not finished", ""],
      changed: ["somebody changed a setting outside Odiseus", ""],
      gone: ["something that Odiseus had set up was removed", ""],
      newer: ["this version of Odiseus has something to adjust", ""],
      unknown: ["it could not be checked", "See Details."],
    },
    see: "See Details for what to do.",
    repair: "Repair", repair_why: "It starts what is stopped and completes what is missing. It does not touch what you changed.",
    decide_first: "First decide what to do with what was changed. Then you can repair the rest.",
    restart: "Restart", keep: "Leave it as it is now", replace: "Put back what Odiseus had",
    keep_why: "If you leave it, Odiseus stops looking after that part.",
    replace_sure: "What was changed there is lost. Go on?", release: "Give it back to Odiseus",
    release_why: "It needs a part that is left to you.",
    yours: "Left to you", yours_why: "Odiseus does not check or repair these parts.",
    doing: { repair: "Repairing…", replace: "Putting it back…", restart: "Restarting…", keep: "Writing it down…", release: "Writing it down…", save: "Making a backup…", resume: "Starting the apps again…", usekey: "Saving…", outside: "Preparing the access away from home…", every: "Saving…", install: "Installing…", bring: "Getting your backup back…", stop: "Turning it off…", start: "Turning it on…", update: "Updating…", rollback: "Going back…", plan: "Looking at what it will do…", other: "Working…" },
    step: (s) => `Step ${s.at} of ${s.of}: ${s.about}`, close_ok: "You can close this page: it goes on.",
    packages: {
      multimedia: { title: "Your films and series at home", why: "Seven apps that work together: ask for something, it is searched, downloaded, given subtitles, and watched.", where: "Films and downloads are kept in", ask: "Where to keep films and downloads" },
      photos: { title: "Your photos at home", why: "Immich saves by itself the photos of your phone, and of your family's, and lets you search them by faces and by what is in them.", where: "Photos are kept in", ask: "Where to keep the photos" },
      files: { title: "Your files at home", why: "OpenCloud keeps your documents, the same on the phone, the computer and the web, and lets you share folders with your family.", where: "Files are kept in", ask: "Where to keep the files" },
    },
    had: "Did you have Odiseus before?", back_why: "If your server broke or you have changed it, connect the disk of the backups and get back your apps, settings, passwords, photos and files.", back_look: "Get a backup back",
    back_none: "There is no backup on the disks that are connected. It is in a folder called odiseus-backups. The disk must be connected and mounted in this server.",
    back_which: "Which backup", back_photos: "with photos and files", back_films: "Where the films and downloads are on this server", back_key: "The key of the backups",
    back_key_why: "It begins with AGE-SECRET-KEY-. You kept it when you turned the backups on.",
    back_what: "The apps come back as they were, with their settings and passwords, and your photos and files if they are beside the backup. The password of the apps is again the one of the old server. Films and downloads are not in a backup: connect their disk or copy them before you begin, because the apps can forget files that they do not find.",
    back_alone: "The photos and files are not beside this backup. If you had one of those packages, use one that has them, or end the line below with --without-copies and write it in the terminal.",
    back_time: "With many photos or files it can take hours. At the end this page stops answering while the apps are downloaded and started, some 15 minutes or more with a slow connection: it is normal. If it does not come back, write this in a terminal of the server:", back_go: "Get it back",
    e_backup_key: "That is not the key of a backup. Copy all of it, from AGE-SECRET-KEY-.",
    more: "You can add", will_stay: "The apps that you have keep their data. Some of them restart for a moment.",
    parts: { "immich-db": "The database of Immich", "immich-cache": "The cache of Immich", "immich-ml": "The search of Immich" },
    connect: "Connect your phone and your computer", copy: "Copy the address", copied: "Copied",
    connect_where: "At home, use the Wi-Fi of your home. To use it anywhere, turn on the access away from home on this page, and also install Tailscale on your devices, with the same account. For somebody else, follow the steps for another person there.",
    connect_mine: "The password of the apps opens everything, so it is only for you. On a device of somebody else, make them an account first and use that one.",
    phone: "Photos on the phone", phone_steps: (url, mail) => ["Install the app called Immich.", `As the address of the server, write ${url}`, `Enter with the user ${mail} and the password of the apps.`, "Touch the icon of the cloud, choose the albums to save and turn the copy on.", "For the family: in Immich, under Administration, make an account for each one."],
    files_phone: "Files on the phone", files_phone_steps: (url) => ["Install the app called OpenCloud.", `Open it and write this address: ${url}`, "A page opens to sign in. Enter with the user admin and the password of the apps, and touch Allow.", "Your folders are there. To open one without internet, choose in its menu to keep it available offline."],
    files_phone_note: "Leave the photos to Immich. On the iPhone, OpenCloud only sends photos while it is open.",
    files_computer: "Files on the computer", files_computer_steps: (url) => ["Install the program called OpenCloud.", `Open it and write this address: ${url}`, "The browser opens to sign in. Enter with the user admin and the password of the apps, and press Allow.", "Accept the folder that it offers, or choose a new and empty one, never one that already has files. Then copy your files into it, and keep the originals until you see them in OpenCloud. What you save in it goes by itself to the server and to your other devices."],
    files_computer_note: "If you delete something in that folder, it is deleted everywhere. It stays in the trash of OpenCloud, and in your copies if there was one.",
    files_family: "An account for each person", files_family_steps: (url) => [`Open ${url}/admin-settings/users and press the button to add one, with a + or New user.`, "Give that person their user and their password. Each one sees only their own files and what is shared with them.", "Each one chooses their language in OpenCloud: the circle with their letter, and Preferences."],
    phone_warn: "Do not delete anything from Google Photos until Immich has nothing left to upload, a second copy has been made after that, and you have got a photo back from it.",
    install_look: "See what it will do", will: "This is what will happen", will_apps: (n) => (n === 1 ? "This app is installed, ready to use:" : "These apps are installed, already connected:"),
    will_docker: "Docker is installed too.", will_free: "free",
    will_time: "It takes a few minutes, as the apps are downloaded.",
    where_why: "It cannot be changed later from here.", own_disk: "This server's own disk",
    tight: (m) => `It does not fit here: this server has ${m.has} GB of memory, and it takes ${m.needs} GB${m.with ? " with the apps that you have" : ""}.`,
    no_space: (have, need) => `There is not enough space there: ${have} free, and ${need} are needed.`,
    prevented: "Something prevents it:", confirm: "Yes, go ahead", cancel: "Cancel",
    app_open: "Open", app_off: "Turn off", app_on: "Turn on", app_manage: "Turn apps off or on",
    off_sure: (a, by) => `Turn off ${a}? It stays off until you turn it on.${by ? ` These apps use it, and go on without it: ${by}.` : ""}`,
    update_title: (n) => (n === 1 ? "There is a new version of one app" : `There are new versions of ${n} apps`),
    update_why: "One after another: each app stops for a moment, its data is copied first, and it goes back by itself if the new version does not work.",
    update_all: "Update", update_sure: "Update now? The apps stop for a moment, one at a time.",
    update_end: "Finish the update", update_back: "Go back to the version before",
    back_sure: "Go back to the version before? What the app saved since the update is kept aside.",
    password: "See the password of the apps", password_why: "The same user and password open all of them.", user: "User", pass: "Password", hide: "Hide",
    copies: "Backups", copies_none: "You have no backups.",
    copies_why: "A backup has the settings and passwords of your apps, not the films. It is encrypted with a key that only you keep: whoever takes this server or the disk cannot open it.",
    copies_begin: "Prepare backups", key_title: "Save this key",
    key_why: "It is shown only this time. Without it nobody can open your backups, not even Odiseus. Keep it outside this server, such as in your password manager.",
    key_copy: "Copy", key_copied: "Copied", key_file: "Save as a file", key_end: "When you have it, write its last 6 characters", key_done: "I have it saved",
    key_old: "The backups made until now still need the key before. Go on?", key_new: "Change the key",
    copies_where: "Where to keep them", copies_every: "How often", every: { day: "Every night", week: "Every week", never: "Never" },
    copies_save: "Save", copies_change: "Change", copies_now: "Make one now", copies_off: "The backups by themselves are off.",
    copies_last: "Last one:", copies_first: "The first one will be made tonight.", copies_at: (e, f, n) => `${e}, in ${f}. The last ${n} are kept.`,
    copies_own: "They are on the disk of the apps. If that disk fails you lose both: connect another one.",
    copies_problem: "The last backup could not be made.", copies_odd: "The last backup is good, but some app did not work after it.", copies_late: "There is no recent backup.",
    copies_night: "Around four in the morning. The apps stop for a moment. If the server is off, it is made when it starts.",
    copies_back: "To use one on another server, install Odiseus there, enter its panel and press \"Get a backup back\".",
    key_text: (d) => `Odiseus: key of the backups, ${d}\nTo use a backup in a new server: sudo odiseus restore <file> --key-file <this file>\nWhoever has this key can open them. Do not keep it next to the backups.`,
    gone_title: "Get back a file or a photo", back_one_why: "If something was deleted or spoiled, it may still be in the second copy. Look first in the trash of Files or Photos, where it is quicker.",
    back_look_gone: "Look for what is missing", back_looking: "Looking in your copies. It can take some minutes.", back_taking: "Taking it out of the copy…", back_words: "Name, folder, person or date, such as 2026-08", back_old: "Also earlier versions",
    gone_none: "Nothing is missing: all that is in your copies is also here.", back_no_match: "Nothing with those words.", back_more: (n, all) => `${n} of ${all}, first what went missing last.`, back_rest: "Show more", back_see: "See the list", back_photo: "Photo or video", back_version: "earlier version",
    back_take: "Get it back", back_all: (f) => `The whole folder «${f}»`, back_ready: "It is ready", back_save: "Download", back_then: "Download it to this device and put it again in Files or Photos. It can be downloaded for an hour.", back_failed: "It could not be done.", back_at: "List made", back_again: "Look again",
    photos: "Your photos and files", photos_last: (when, n) => `Copied ${when} (${n}).`, photos_first: "They are copied after the next backup. The first time can take hours.",
    photos_none: "Your photos and files have no second copy. If the disk fails, you lose them.", photos_off: "What is new in your photos and files is not being copied. If the disk fails, you lose them.", photos_own: "The copy of your photos and files is on the disk of the apps. If that disk fails you lose both: connect another one.",
    photos_running: "Copying what is new.", photos_ending: "Everything is copied. Checking the copies.", photos_done: (a, b) => `${a} of ${b}`, photos_stop: "Stop it", photos_sure: "The next backup carries on from here. Stop it now?",
    photos_problem: "The last copy of your photos and files did not end.", photos_damaged: "Part of the copies of your photos and files is damaged. Begin again on another disk.",
    away: "Away from home", away_why: "Your apps open only at home. With a tunnel, your devices open the same addresses anywhere.",
    away_look: "Use it away from home", away_will: ["It uses Tailscale, a company that offers this free for personal use. You sign in with an account of yours.",
      "Nothing is opened to the internet. Only your devices with Tailscale get in, and only to your apps and this page: not to the rest of your home.",
      "Tailscale knows which devices you have and when they connect. It cannot read what they send."],
    away_wait: "Getting the link to sign in…", away_sign: "Sign in to Tailscale", away_sign_why: "Open the link, or point the camera of your phone at it, and sign in or make an account. Do not send it to anyone: whoever opens it gets this server in their network.",
    away_link: "Show the link", away_doubt: "If something does not open",
    away_doubts: ["A device with Tailscale on opens only your apps and this page, by their names, also at home. To use anything else of the server from it, such as SSH, turn Tailscale off on it.", "If the tunnel fails while you are at home, turn Tailscale off on the device and everything opens as before.", "On a computer with Linux, run also: sudo tailscale set --accept-routes"],
    notices: "Notices on your phone", notices_why: "Your server tells you if a backup fails, if a disk is missing or if there is little space. The notice arrives with this page closed. A server that is off cannot tell you anything.",
    notices_on: "Tell me on this device", notices_here: "This device", notices_try: "This device gets notices. One has been sent to try it: if it does not arrive in a minute, look at the notices of the browser in the settings of the device.",
    notices_apple: "An iPhone or iPad only takes notices from pages on its home screen:", notices_apple_steps: ["In Safari, touch the share button (a square with an arrow).", "Choose \"Add to Home Screen\" and then \"Add\".", "Open Odiseus from its new icon, sign in, and come back here."],
    notices_unable: "This browser has no notices. Try with Chrome, Edge, Firefox or Safari.", e_no_permission: "You have not let this page send notices. It is changed in the settings of the browser.", e_notices: "This browser does not take notices now. Try with another one.", e_notices_many: "There are too many devices with notices. Remove one first.",
    who_you: "You", who_all: "Your devices open everything.", who_opens: "Opens:", who_none: "Opens nothing until you choose.", who_nobody: "Devices of nobody in particular",
    who_pick: "Choose apps", who_pick_why: "They will open these from anywhere, with all their devices. Each app still asks for a user: make one for them inside it. When they come in is written down below, so tell them.", who_save: "Save",
    visits: "Who has come in", visits_why: "The last visits from outside. Only which app and when, not what was done in it.", visits_none: "Nobody yet.", visits_to: "to", visits_no: "could not come in", visits_panel: "this page",
    who_now: "connected now", who_seen: "last seen", who_block: "Block", who_allow: "Allow", who_blocked: "Blocked",
    who_block_sure: "This device will open nothing of your server through the tunnel. If you have lost it, remove it on the website of Tailscale too. Go on?",
    who_damaged: "What you had chosen about who comes in cannot be read, so nobody comes in from outside.", who_over: "Start over", who_over_sure: "Your devices come in again, also the ones that you had blocked, and other people open nothing until you choose. Go on?",
    who_add: "Add a phone, a computer or a person", who_mine: "One of yours", who_mine_steps: ["Point its camera at this, or look for Tailscale in its store, and install it.", "Sign in with the same account as this server and turn it on.", "It appears here, and the addresses are the same as always."],
    who_other: "Another person", who_other_steps: ["Open the website with the button below, choose \"Invite external users\" and write their email.", "They accept, install Tailscale and sign in with their own account.", "They appear here. Until you choose their apps they open nothing."], who_invite: "Invite on the website of Tailscale",
    away_open: "Open Tailscale", away_as: "Signed in as",
    away_approve: "One step is left on the website of Tailscale", away_approve_steps: (a) => ["Open it with the button below and sign in with the same account.", "Find odiseus, open its menu (the three dots) and choose \"Edit route settings\". If it asks to approve the server itself, do that first.", `Turn on ${a} and save. This page shows it by itself.`],
    away_again: "If your server had this working before, its address at home has changed. To avoid it, keep the address fixed in your router.",
    away_ready: "Your apps open away from home.",
    away_key: (d) => `In ${d} days you will have to sign in again. To avoid it, in the menu of odiseus on that website choose "Disable key expiry".`,
    away_offline: "The tunnel has no connection. It tries again by itself. Check that the server has internet.", away_stopped: "The tunnel is stopped.", away_on: "Turn it on again",
    away_off: "Turn it off", away_off_sure: "Turn off the access away from home? If you are not at home now, you will lose this page until you are back.",
    e_key: "Those are not the last 6 characters of the key.",
    work_done: "Done.", work_failed: "It could not finish. Below is what is still wrong.", work_failed_fine: "The last thing asked for could not finish, but nothing is wrong now.",
    states: { right: "Works", wrong: "Needs a look", waiting: "Waits for another part", manual: "Partly left to you", off: "Off" },
  },
  es: {
    enter: "Entrar", hello: "Tu servidor",
    enter_why: "Usa tu huella, tu cara o tu PIN en un dispositivo que hayas añadido.",
    lost: "No tengo mi dispositivo", code: "Código de recuperación", use_code: "Entrar con el código",
    code_why: "Uno de los diez códigos que guardaste. Cada uno sirve una vez.", back: "Volver",
    not_ready: "Todavía no puede entrar ningún dispositivo",
    not_ready_why: "Ejecuta esta orden en el servidor. Te dará un enlace para añadir este dispositivo.",
    lost_all: "Si tampoco tienes códigos, ejecuta esto en el servidor:",
    add_first: "Añade este dispositivo",
    add_first_why: "Desde ahora entrarás con su huella, su cara o su PIN. No hay contraseña.",
    name: "Nombre del dispositivo", my_phone: "Mi móvil", my_computer: "Mi ordenador",
    add: "Añadir", codes_title: "Guarda ahora estos códigos",
    codes_why: "Si pierdes tus dispositivos, un código te deja entrar. Guárdalos fuera de este dispositivo, por ejemplo en papel. No se vuelven a mostrar.",
    copy: "Copiar", copied: "Copiados", saved: "Ya los he guardado",
    apps: "Tus aplicaciones", no_apps: "Todavía no hay aplicaciones.",
    devices: "Dispositivos que pueden entrar", added: "Añadido", used: "último uso", remove: "Quitar",
    remove_sure: "¿Quitar este dispositivo? Se cierran sus sesiones abiertas.",
    add_here: "Añadir este dispositivo", add_other: "Añadir otro dispositivo",
    other_why: "Apunta aquí con la cámara del otro dispositivo, o abre en él el enlace. Sirve una vez, durante 15 minutos. No se lo envíes a nadie.", new_codes: "Códigos de recuperación nuevos",
    codes_left: "Códigos de recuperación que quedan:", new_codes_sure: "Los códigos que tienes dejarán de servir. ¿Seguir?",
    leave: "Salir", leave_all: "Cerrar todas las sesiones", security: "Entrada",
    again: "Confirma que eres tú y vuelve a intentarlo.",
    e_link: "Este enlace ya se usó o es demasiado antiguo. Crea otro en el servidor.",
    e_code: "Ese código no es correcto o ya se usó.",
    e_device: "Este dispositivo no ha podido entrar. Vuelve a intentarlo.",
    e_last_device: "Es el único dispositivo que puede entrar. Añade antes otro.",
    e_cancel: "Se canceló, o este dispositivo no tiene una llave para este servidor.",
    e_known: "Este dispositivo ya estaba añadido.",
    e_no_passkey: "Este navegador no puede usar llaves de acceso.",
    e_failed: "Odiseus ha fallado. El motivo está en el registro del servidor.",
    e_net: "El servidor no responde.",
    e_busy: "Odiseus ya está haciendo algo. Espera a que termine.",
    all_good: "Todo va bien", some_bad: (n) => (n === 1 ? "Hay una cosa que mirar" : `Hay ${n} cosas que mirar`),
    looking: "Mirando tu servidor…", never: "Todavía no he podido mirar tu servidor",
    unsure: "Ahora mismo no sé cómo está tu servidor",
    look_failed: "La última revisión no pudo terminar", looked: "Última revisión:", look: "Volver a mirar", details: "Detalles",
    server: "El servidor", caddy: "La entrada a las aplicaciones",
    kinds: {
      disk: ["el disco con tus datos no está conectado", "Conéctalo y vuelve a mirar."],
      space: ["queda muy poco espacio en el disco", "Borra algo que no necesites y vuelve a mirar."],
      update: ["una actualización se quedó a medias", "Puedes terminarla o volver atrás."],
      name: ["su nombre o su certificado necesita atención", "Odiseus lo vuelve a intentar solo. Si sigue igual, mira Detalles."],
      copies: ["no hay una copia de seguridad reciente", "Mira más abajo, en Copias de seguridad."],
      outside: ["el acceso desde fuera de casa necesita atención", "Mira más abajo, en Fuera de casa."],
      backup: ["una copia de seguridad se cortó y dejó las aplicaciones paradas", ""],
      port: ["otro programa usa un puerto que Odiseus necesita", "En Detalles puedes ver cuál es."],
      stopped: ["está parada", ""], silent: ["está encendida, pero no responde", ""],
      missing: ["falta una parte de su configuración", ""], unfinished: ["su configuración no llegó a terminar", ""],
      changed: ["alguien cambió un ajuste fuera de Odiseus", ""],
      gone: ["alguien quitó algo que Odiseus había preparado", ""],
      newer: ["esta versión de Odiseus tiene algo que ajustar", ""],
      unknown: ["no se ha podido comprobar", "Mira Detalles."],
    },
    see: "En Detalles tienes qué hacer.",
    repair: "Reparar", repair_why: "Enciende lo que está parado y completa lo que falta. No toca lo que tú hayas cambiado.",
    decide_first: "Decide antes qué hacer con lo que se cambió. Después podrás reparar el resto.",
    restart: "Reiniciar", keep: "Dejarlo como está ahora", replace: "Volver a lo que puso Odiseus",
    keep_why: "Si lo dejas, Odiseus deja de cuidar esa parte.",
    replace_sure: "Se perderá lo que se cambió ahí. ¿Seguir?", release: "Devolvérselo a Odiseus",
    release_why: "Necesita una parte que está a tu cargo.",
    yours: "A tu cargo", yours_why: "Odiseus no comprueba ni repara estas partes.",
    doing: { repair: "Reparando…", replace: "Volviendo a ponerlo…", restart: "Reiniciando…", keep: "Apuntándolo…", release: "Apuntándolo…", save: "Haciendo una copia de seguridad…", resume: "Encendiendo las aplicaciones…", usekey: "Guardando…", outside: "Preparando el acceso desde fuera de casa…", every: "Guardando…", install: "Instalando…", bring: "Recuperando tu copia…", stop: "Apagándola…", start: "Encendiéndola…", update: "Actualizando…", rollback: "Volviendo atrás…", plan: "Mirando qué va a hacer…", other: "Trabajando…" },
    step: (s) => `Paso ${s.at} de ${s.of}: ${s.about}`, close_ok: "Puedes cerrar esta página: el trabajo sigue.",
    packages: {
      multimedia: { title: "Tus películas y series en casa", why: "Siete aplicaciones que trabajan juntas: pides algo, se busca, se descarga, se le ponen subtítulos y lo ves.", where: "Las películas y descargas se guardan en", ask: "Dónde guardar películas y descargas" },
      photos: { title: "Tus fotos en casa", why: "Immich guarda solo las fotos de tu móvil y de los de tu familia, y te deja buscarlas por caras y por lo que sale en ellas.", where: "Las fotos se guardan en", ask: "Dónde guardar las fotos" },
      files: { title: "Tus archivos en casa", why: "OpenCloud guarda tus documentos, los mismos en el móvil, el ordenador y la web, y te deja compartir carpetas con tu familia.", where: "Los archivos se guardan en", ask: "Dónde guardar los archivos" },
    },
    had: "¿Ya tenías Odiseus?", back_why: "Si se rompió tu servidor o lo has cambiado, conecta el disco de las copias y recupera tus aplicaciones, ajustes, contraseñas, fotos y archivos.", back_look: "Recuperar una copia",
    back_none: "No hay ninguna copia en los discos conectados. Está en una carpeta que se llama odiseus-backups. El disco tiene que estar conectado y montado en este servidor.",
    back_which: "Qué copia", back_photos: "con fotos y archivos", back_films: "Dónde están las películas y descargas en este servidor", back_key: "La clave de las copias",
    back_key_why: "Empieza por AGE-SECRET-KEY-. La guardaste al activar las copias.",
    back_what: "Las aplicaciones vuelven como estaban, con sus ajustes y contraseñas, y tus fotos y archivos si están junto a la copia. La contraseña de las aplicaciones vuelve a ser la del servidor anterior. Las películas y descargas no van en la copia: conecta su disco o cópialas antes de empezar, porque las aplicaciones pueden olvidar los archivos que no encuentran.",
    back_alone: "Las fotos y archivos no están junto a esta copia. Si tenías alguno de esos paquetes, usa una que los tenga, o escribe la línea de abajo en la terminal con --without-copies al final.",
    back_time: "Con muchas fotos o archivos puede tardar horas. Al final esta página deja de responder mientras se descargan y arrancan las aplicaciones, unos 15 minutos o más si tu conexión es lenta: es normal. Si no vuelve, escribe esto en una terminal del servidor:", back_go: "Recuperarla",
    e_backup_key: "Esa no es la clave de una copia. Cópiala entera, desde AGE-SECRET-KEY-.",
    more: "Puedes añadir", will_stay: "Las aplicaciones que ya tienes conservan sus datos. Algunas se reinician un momento.",
    parts: { "immich-db": "La base de datos de Immich", "immich-cache": "La memoria rápida de Immich", "immich-ml": "El buscador de Immich" },
    connect: "Conectar tu móvil y tu ordenador", copy: "Copiar la dirección", copied: "Copiada",
    connect_where: "En casa, usa el wifi de tu casa. Para usarlo en cualquier sitio, activa en esta página el acceso fuera de casa e instala también Tailscale en tus dispositivos, con la misma cuenta. Para otra persona, sigue allí los pasos de otra persona.",
    connect_mine: "La contraseña de las aplicaciones lo abre todo, así que es solo para ti. En un dispositivo de otra persona, créale antes su cuenta y usa esa.",
    phone: "Las fotos en el móvil", phone_steps: (url, mail) => ["Instala la aplicación Immich.", `Como dirección del servidor, escribe ${url}`, `Entra con el usuario ${mail} y la contraseña de las aplicaciones.`, "Toca el icono de la nube, elige los álbumes que quieres guardar y enciende la copia.", "Para tu familia: en Immich, en Administración, crea una cuenta para cada persona."],
    files_phone: "Los archivos en el móvil", files_phone_steps: (url) => ["Instala la aplicación OpenCloud.", `Ábrela y escribe esta dirección: ${url}`, "Se abre una página para entrar. Entra con el usuario admin y la contraseña de las aplicaciones, y toca «Allow» (permitir).", "Ahí están tus carpetas. Para abrir una sin internet, elige en su menú que esté disponible sin conexión."],
    files_phone_note: "Deja las fotos para Immich. En el iPhone, OpenCloud solo sube fotos mientras está abierta.",
    files_computer: "Los archivos en el ordenador", files_computer_steps: (url) => ["Instala el programa OpenCloud.", `Ábrelo y escribe esta dirección: ${url}`, "Se abre el navegador para entrar. Entra con el usuario admin y la contraseña de las aplicaciones, y pulsa «Allow» (permitir).", "Acepta la carpeta que te propone o elige una nueva y vacía, nunca una que ya tenga archivos. Después copia en ella tus archivos, y guarda los originales hasta que los veas en OpenCloud. Lo que guardes en ella va solo al servidor y a tus otros dispositivos."],
    files_computer_note: "Si borras algo en esa carpeta, se borra en todas partes. Queda en la papelera de OpenCloud, y en tus copias si ya se había hecho una.",
    files_family: "Una cuenta para cada persona", files_family_steps: (url) => [`Abre ${url}/admin-settings/users y pulsa el botón de añadir, con un + o «New user» (nuevo usuario).`, "Dale a esa persona su usuario y su contraseña. Cada una ve solo sus archivos y lo que se comparte con ella.", "Cada una elige su idioma en OpenCloud: el círculo con su letra, arriba a la derecha, y Preferences (preferencias)."],
    phone_warn: "No borres nada de Google Fotos hasta que a Immich no le quede nada por subir, se haya hecho después una segunda copia y hayas recuperado una foto de ella.",
    install_look: "Ver qué va a hacer", will: "Esto es lo que va a pasar", will_apps: (n) => (n === 1 ? "Se instala esta aplicación, lista para usar:" : "Se instalan estas aplicaciones, ya conectadas entre sí:"),
    will_docker: "También se instala Docker.", will_free: "libres",
    will_time: "Tarda unos minutos, porque se descargan las aplicaciones.",
    where_why: "Después no se puede cambiar desde aquí.", own_disk: "El disco del propio servidor",
    tight: (m) => `Aquí no cabe: este servidor tiene ${m.has} GB de memoria y hacen falta ${m.needs} GB${m.with ? " junto a las aplicaciones que ya tienes" : ""}.`,
    no_space: (have, need) => `Ahí no hay espacio suficiente: quedan ${have} libres y hacen falta ${need}.`,
    prevented: "Hay algo que lo impide:", confirm: "Sí, adelante", cancel: "Cancelar",
    app_open: "Abrir", app_off: "Apagar", app_on: "Encender", app_manage: "Apagar o encender aplicaciones",
    off_sure: (a, by) => `¿Apagar ${a}? Seguirá apagada hasta que la enciendas.${by ? ` Estas aplicaciones la usan y seguirán sin ella: ${by}.` : ""}`,
    update_title: (n) => (n === 1 ? "Hay una versión nueva de una aplicación" : `Hay versiones nuevas de ${n} aplicaciones`),
    update_why: "Una detrás de otra: cada aplicación se para un momento, antes se copian sus datos, y vuelve sola a la versión anterior si la nueva no funciona.",
    update_all: "Actualizar", update_sure: "¿Actualizar ahora? Las aplicaciones se paran un momento, de una en una.",
    update_end: "Terminar la actualización", update_back: "Volver a la versión anterior",
    back_sure: "¿Volver a la versión anterior? Lo que la aplicación guardó después de actualizar se conserva aparte.",
    password: "Ver la contraseña de las aplicaciones", password_why: "El mismo usuario y contraseña abren todas.", user: "Usuario", pass: "Contraseña", hide: "Ocultar",
    copies: "Copias de seguridad", copies_none: "No tienes copias de seguridad.",
    copies_why: "Una copia lleva los ajustes y contraseñas de tus aplicaciones, no las películas. Va cifrada con una clave que solo tienes tú: quien se lleve el servidor o el disco no puede abrirla.",
    copies_begin: "Preparar las copias", key_title: "Guarda esta clave",
    key_why: "Solo se enseña esta vez. Sin ella nadie puede abrir tus copias, ni siquiera Odiseus. Guárdala fuera de este servidor, por ejemplo en tu gestor de contraseñas.",
    key_copy: "Copiar", key_copied: "Copiada", key_file: "Guardar en un archivo", key_end: "Cuando la tengas, escribe sus 6 últimos caracteres", key_done: "Ya la tengo guardada",
    key_old: "Las copias hechas hasta ahora seguirán necesitando la clave anterior. ¿Seguir?", key_new: "Cambiar la clave",
    copies_where: "Dónde guardarlas", copies_every: "Cada cuánto", every: { day: "Cada noche", week: "Cada semana", never: "Nunca" },
    copies_save: "Guardar", copies_change: "Cambiar", copies_now: "Hacer una ahora", copies_off: "Las copias automáticas están apagadas.",
    copies_last: "Última:", copies_first: "La primera se hará esta noche.", copies_at: (e, f, n) => `${e}, en ${f}. Se guardan las ${n} últimas.`,
    copies_own: "Están en el mismo disco que las aplicaciones. Si ese disco falla lo pierdes todo: conecta otro.",
    copies_problem: "La última copia no se pudo hacer.", copies_odd: "La última copia está bien, pero después alguna aplicación no funcionaba.", copies_late: "No hay ninguna copia reciente.",
    copies_night: "Sobre las cuatro de la madrugada. Las aplicaciones se paran un momento. Si el servidor está apagado, se hace al encenderlo.",
    copies_back: "Para usar una en otro servidor, instala allí Odiseus, entra en su panel y pulsa «Recuperar una copia».",
    key_text: (d) => `Odiseus: clave de las copias de seguridad, ${d}\nPara usar una copia en otro servidor: sudo odiseus restore <archivo> --key-file <este archivo>\nQuien tenga esta clave puede abrirlas. No la guardes junto a las copias.`,
    gone_title: "Recuperar un archivo o una foto", back_one_why: "Si algo se borró o se estropeó, puede seguir en la segunda copia. Mira antes en la papelera de Archivos o de Fotos, que es más rápido.",
    back_look_gone: "Buscar lo que falta", back_looking: "Buscando en tus copias. Puede tardar unos minutos.", back_taking: "Sacándolo de la copia…", back_words: "Nombre, carpeta, persona o fecha, como 2026-08", back_old: "También versiones anteriores",
    gone_none: "No falta nada: todo lo que hay en tus copias está también aquí.", back_no_match: "No hay nada con esas palabras.", back_more: (n, all) => `${n} de ${all}, primero lo último que falta.`, back_rest: "Ver más", back_see: "Ver la lista", back_photo: "Foto o vídeo", back_version: "versión anterior",
    back_take: "Recuperar", back_all: (f) => `Toda la carpeta «${f}»`, back_ready: "Ya está listo", back_save: "Descargar", back_then: "Descárgalo en este dispositivo y vuelve a ponerlo en Archivos o en Fotos. Se puede descargar durante una hora.", back_failed: "No se ha podido hacer.", back_at: "Lista hecha el", back_again: "Buscar otra vez",
    photos: "Tus fotos y archivos", photos_last: (when, n) => `Copiados el ${when} (${n}).`, photos_first: "Se copian después de la próxima copia de seguridad. La primera vez puede tardar horas.",
    photos_none: "Tus fotos y archivos no tienen una segunda copia. Si el disco falla, los pierdes.", photos_off: "Lo nuevo de tus fotos y archivos no se está copiando. Si el disco falla, lo pierdes.", photos_own: "La copia de tus fotos y archivos está en el mismo disco que las aplicaciones. Si ese disco falla lo pierdes todo: conecta otro.",
    photos_running: "Copiando lo nuevo.", photos_ending: "Ya está todo copiado. Comprobando las copias.", photos_done: (a, b) => `${a} de ${b}`, photos_stop: "Parar", photos_sure: "La próxima copia sigue desde aquí. ¿Parar ahora?",
    photos_problem: "La última copia de tus fotos y archivos no terminó.", photos_damaged: "Una parte de las copias de tus fotos y archivos está dañada. Empieza de nuevo en otro disco.",
    away: "Fuera de casa", away_why: "Tus aplicaciones solo se abren en casa. Con un túnel, tus dispositivos abren las mismas direcciones en cualquier sitio.",
    away_look: "Usarlo fuera de casa", away_will: ["Usa Tailscale, una empresa que lo ofrece gratis para uso personal. Entras con una cuenta tuya.",
      "No se abre nada a internet. Solo entran tus dispositivos con Tailscale, y solo a tus aplicaciones y a esta página: no al resto de tu casa.",
      "Tailscale sabe qué dispositivos tienes y cuándo se conectan. No puede leer lo que envían."],
    away_wait: "Pidiendo el enlace para entrar…", away_sign: "Entra en Tailscale", away_sign_why: "Abre el enlace, o apunta con la cámara del móvil, y entra o crea una cuenta. No se lo mandes a nadie: quien lo abra se queda este servidor en su red.",
    away_link: "Ver el enlace", away_doubt: "Si algo no se abre",
    away_doubts: ["Un dispositivo con Tailscale encendido abre solo tus aplicaciones y esta página, por su nombre, también en casa. Para usar otra cosa del servidor desde él, como SSH, apaga ahí Tailscale.", "Si el túnel falla estando en casa, apaga Tailscale en el dispositivo y todo se abre como antes.", "En un ordenador con Linux, ejecuta además: sudo tailscale set --accept-routes"],
    notices: "Avisos en el móvil", notices_why: "Tu servidor te avisa si falla una copia, si falta un disco o si queda poco espacio. El aviso llega con esta página cerrada. Un servidor apagado no puede avisarte de nada.",
    notices_on: "Avisarme en este dispositivo", notices_here: "Este dispositivo", notices_try: "Este dispositivo recibe avisos. Se ha enviado uno para probar: si no llega en un minuto, mira los avisos del navegador en los ajustes del dispositivo.",
    notices_apple: "Un iPhone o iPad solo acepta avisos de páginas que están en su pantalla de inicio:", notices_apple_steps: ["En Safari, toca el botón de compartir (un cuadrado con una flecha).", "Elige «Añadir a pantalla de inicio» y luego «Añadir».", "Abre Odiseus desde su icono nuevo, entra, y vuelve aquí."],
    notices_unable: "Este navegador no tiene avisos. Prueba con Chrome, Edge, Firefox o Safari.", e_no_permission: "No has dejado que esta página te avise. Se cambia en los ajustes del navegador.", e_notices: "Este navegador no acepta avisos ahora. Prueba con otro.", e_notices_many: "Hay demasiados dispositivos con avisos. Quita uno antes.",
    who_you: "Tú", who_all: "Tus dispositivos lo abren todo.", who_opens: "Abre:", who_none: "No abre nada hasta que elijas.", who_nobody: "Dispositivos de nadie en concreto",
    who_pick: "Elegir aplicaciones", who_pick_why: "Podrá abrirlas desde cualquier sitio, con todos sus dispositivos. Cada aplicación le seguirá pidiendo un usuario: créaselo dentro de ella. Abajo queda apuntado cuándo entra, así que díselo.", who_save: "Guardar",
    visits: "Quién ha entrado", visits_why: "Las últimas visitas desde fuera. Solo qué aplicación y cuándo, no lo que se hizo en ella.", visits_none: "Todavía nadie.", visits_to: "a", visits_no: "no pudo entrar", visits_panel: "esta página",
    who_now: "conectado ahora", who_seen: "visto por última vez:", who_block: "Bloquear", who_allow: "Permitir", who_blocked: "Bloqueado",
    who_block_sure: "Este dispositivo no abrirá nada de tu servidor por el túnel. Si lo has perdido, quítalo también en la web de Tailscale. ¿Seguir?",
    who_damaged: "No se puede leer lo que habías elegido sobre quién entra, así que nadie entra desde fuera.", who_over: "Empezar de nuevo", who_over_sure: "Volverán a entrar tus dispositivos, también los que tenías bloqueados, y las demás personas no abrirán nada hasta que elijas. ¿Seguir?",
    who_add: "Añadir un móvil, un ordenador o a una persona", who_mine: "Uno tuyo", who_mine_steps: ["Apunta con su cámara a esto, o busca Tailscale en su tienda, e instálalo.", "Entra con la misma cuenta que este servidor y actívalo.", "Aparece aquí, y las direcciones son las de siempre."],
    who_other: "Otra persona", who_other_steps: ["Abre la web con el botón de abajo, elige \"Invite external users\" y escribe su correo.", "Esa persona acepta, instala Tailscale y entra con su propia cuenta.", "Aparece aquí. Hasta que elijas sus aplicaciones no abre nada."], who_invite: "Invitar en la web de Tailscale",
    away_open: "Abrir Tailscale", away_as: "Cuenta:",
    away_approve: "Falta un paso en la web de Tailscale", away_approve_steps: (a) => ["Ábrela con el botón de abajo y entra con la misma cuenta.", "Busca odiseus, abre su menú (los tres puntos) y elige \"Edit route settings\". Si pide aprobar el propio servidor, hazlo antes.", `Activa ${a} y guarda. Esta página lo nota sola.`],
    away_again: "Si esto ya te funcionaba, es que la dirección del servidor en casa ha cambiado. Para evitarlo, déjala fija en tu router.",
    away_ready: "Tus aplicaciones se abren fuera de casa.",
    away_key: (d) => `Dentro de ${d} días tendrás que volver a entrar. Para evitarlo, en el menú de odiseus en esa web elige "Disable key expiry".`,
    away_offline: "El túnel no tiene conexión. Lo vuelve a intentar solo. Comprueba que el servidor tiene internet.", away_stopped: "El túnel está parado.", away_on: "Volver a encenderlo",
    away_off: "Apagarlo", away_off_sure: "¿Apagar el acceso desde fuera de casa? Si ahora no estás en casa, perderás esta página hasta que vuelvas.",
    e_key: "Esos no son los 6 últimos caracteres de la clave.",
    work_done: "Hecho.", work_failed: "No ha podido terminar. Debajo está lo que sigue mal.", work_failed_fine: "Lo último que se pidió no pudo terminar, pero ahora no hay nada mal.",
    states: { right: "Funciona", wrong: "Necesita atención", waiting: "Espera a otra parte", manual: "En parte a tu cargo", off: "Apagada" },
  },
};
const lang = navigator.language.startsWith("es") ? "es" : "en";
const t = words[lang];
document.documentElement.lang = lang;
const main = document.getElementById("main");

// make("p", {class: "soft"}, "text", child…)
function make(tag, props = {}, ...children) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (k.startsWith("on")) e.addEventListener(k.slice(2), v);
    else if (v === true) e.setAttribute(k, "");
    else if (v !== false && v != null) e.setAttribute(k, v);
  }
  e.append(...children.filter((c) => c != null));
  return e;
}
const show = (...parts) => main.replaceChildren(...parts.filter(Boolean));

class Refused extends Error {}

async function call(path, body) {
  let r;
  try {
    r = await fetch(path, body === undefined ? {} : {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body),
    });
  } catch {
    throw new Refused("net");
  }
  const answer = await r.json().catch(() => ({}));
  if (!r.ok) throw new Refused(r.status === 502 ? "net" : answer.error ?? "failed");
  return answer;
}

// WebAuthn speaks in bytes; the server, in base64 for addresses.
const bytes = (s) => Uint8Array.from(atob(s.replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0));
const text = (b) => btoa(String.fromCharCode(...new Uint8Array(b))).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");

async function passkey(how, options) {
  if (!navigator.credentials || !window.PublicKeyCredential) throw new Refused("no_passkey");
  options.challenge = bytes(options.challenge);
  if (options.user) options.user.id = bytes(options.user.id);
  for (const list of [options.allowCredentials, options.excludeCredentials]) {
    for (const c of list ?? []) c.id = bytes(c.id);
  }
  let c;
  try {
    c = await navigator.credentials[how]({ publicKey: options });
  } catch (e) {
    throw new Refused(e.name === "InvalidStateError" ? "known" : "cancel");
  }
  const r = c.response;
  const response = { clientDataJSON: text(r.clientDataJSON) };
  if (how === "create") {
    response.attestationObject = text(r.attestationObject);
    response.transports = r.getTransports?.();
  } else {
    response.authenticatorData = text(r.authenticatorData);
    response.signature = text(r.signature);
    response.userHandle = r.userHandle ? text(r.userHandle) : null;
  }
  return { id: c.id, rawId: text(c.rawId), type: c.type, response, extensions: c.getClientExtensionResults() };
}

async function enter() {
  const { id, question } = await call("/api/enter/start", {});
  await call("/api/enter/finish", { id, answer: await passkey("get", question.publicKey) });
}

// Asks for the passkey only if it is needed, without losing what is on the page.
const sure = (ask) => ask().catch(async (e) => {
  if (e.message !== "again") throw e;
  await enter();
  return ask();
});

async function addDevice(name, link) {
  const { id, question } = await call("/api/device/start", { name, link });
  return call("/api/device/finish", { id, answer: await passkey("create", question.publicKey) });
}

// A button that works once at a time and says what went wrong next to it.
function button(label, action, kind = "") {
  const b = make("button", { type: "button", class: kind }, label);
  b.addEventListener("click", () => run(b, action));
  return b;
}
async function run(b, action) {
  b.parentElement.querySelector(".bad")?.remove();
  b.disabled = true;
  try {
    await action(b);
  } catch (e) {
    if (!(e instanceof Refused)) console.error(e);
    const why = e instanceof Refused ? e.message : "failed";
    if (why === "enter") return start();
    const says = make("p", { class: "bad", role: "alert" }, why === "again" ? t.again : t[`e_${why}`] ?? t.e_failed);
    b.after(says);
    if (why === "again") says.after(button(t.enter, async () => { await enter(); await start(); }));
  } finally {
    b.disabled = false;
  }
}

const guessName = () => (/Android|iPhone|iPad|Mobile/.test(navigator.userAgent) ? t.my_phone : t.my_computer);
const day = (s) => new Date(s * 1000).toLocaleDateString(lang, { dateStyle: "medium" });
const command = () => make("p", {}, make("code", {}, "sudo odiseus panel link"));

function addPage(link) {
  const name = make("input", { value: guessName(), maxlength: 40, autocomplete: "off" });
  show(make("section", {},
    make("h1", {}, t.add_first), make("p", {}, t.add_first_why),
    make("label", {}, t.name, name),
    button(t.add, async () => {
      const { codes } = await addDevice(name.value, link);
      return codes ? codesPage(codes) : start();
    }, "main")));
}

function codesPage(codes) {
  const copy = button(t.copy, async () => {
    await navigator.clipboard.writeText(codes.join("\n"));
    copy.textContent = t.copied;
  });
  show(make("section", {},
    make("h1", {}, t.codes_title), make("p", {}, t.codes_why),
    make("ul", { class: "codes" }, ...codes.map((c) => make("li", {}, c))),
    make("p", {}, copy), button(t.saved, start, "main")));
}

function picture({ width, dark }) {
  // Black on white with a margin in any theme, or cameras do not read it.
  const size = 6, edge = 4, side = (width + 2 * edge) * size;
  const canvas = make("canvas", { width: side, height: side, class: "qr", role: "img", "aria-label": "QR" });
  const ink = canvas.getContext("2d");
  ink.fillStyle = "#fff";
  ink.fillRect(0, 0, side, side);
  ink.fillStyle = "#000";
  [...dark].forEach((d, i) => {
    if (d === "1") ink.fillRect((i % width + edge) * size, (Math.floor(i / width) + edge) * size, size, size);
  });
  return canvas;
}

function otherPage(code) {
  show(make("section", {}, make("h1", {}, t.add_other), make("p", {}, t.other_why), picture(code),
    make("p", { class: "soft link" }, code.link)), make("p", {}, button(t.back, start)));
}

function enterPage() {
  show(make("section", {},
    make("h1", {}, t.hello), make("p", {}, t.enter_why),
    button(t.enter, async () => { await enter(); await start(); }, "main")),
  make("p", {}, button(t.lost, lostPage)));
}

function lostPage() {
  const code = make("input", { autocomplete: "off", autocapitalize: "characters", spellcheck: "false" });
  const go = button(t.use_code, async () => { await call("/api/enter/code", { code: code.value }); await start(); }, "main");
  code.addEventListener("keydown", (e) => { if (e.key === "Enter") go.click(); });
  show(make("section", {}, make("label", {}, t.code, code), make("p", { class: "soft" }, t.code_why), go),
    make("section", {}, make("p", {}, t.lost_all), command()),
    make("p", {}, button(t.back, enterPage)));
}

const capital = (s) => t.parts[s] ?? ({ qbittorrent: "qBittorrent", opencloud: "OpenCloud" }[s] ?? (s.charAt(0).toUpperCase() + s.slice(1)));
const nameOf = (about) => (about === "host" ? t.server : about === "caddy" ? t.caddy : capital(about));

// How the server is. It draws itself again while something is being done.
function status(apps) {
  const box = make("section", { class: "status" }), news = make("section", { class: "news" }), copies = make("section", { class: "news" }), tunnel = make("section", { class: "news" });
  const turns = make("ul"), warned = make("div");
  let drawn = "", clock, seen = false, tired = false, asked = false;
  const want = (order) => async () => { await call("/api/do", order); seen = !["look", "plan"].includes(order.do); tired = false; await refresh(); };

  const matter = (m) => {
    const [what, hint] = t.kinds[m.kind] ?? t.kinds.unknown;
    const a = m.action, buttons = [];
    let note = hint;
    if (a.do === "restart") buttons.push(button(t.restart, want({ do: "restart", app: a.app })));
    else if (a.do === "release") {
      note = t.release_why;
      buttons.push(button(t.release, want({ do: "release", id: a.id })));
    } else if (a.do === "decide") {
      note = t.keep_why;
      if (a.replace) buttons.push(button(t.replace, async () => {
        if (confirm(`${a.id}\n\n${t.replace_sure}`)) await want({ do: "replace", id: a.id, seen: a.seen })();
      }));
      buttons.push(button(t.keep, want({ do: "keep", id: a.id })));
    } else if (a.do === "update") {
      buttons.push(button(t.update_end, want({ do: "finish", app: a.app })), button(t.update_back, async () => {
        if (confirm(t.back_sure)) await want({ do: "rollback", app: a.app })();
      }));
    } else if (a.do === "words" && !hint) note = t.see;
    return make("li", { class: "matter" }, make("p", {}, make("b", {}, nameOf(m.about)), `: ${what}.`),
      a.id ? make("p", { class: "soft" }, make("code", {}, a.id)) : null,
      note ? make("p", { class: "soft" }, note) : null,
      buttons.length ? make("div", { class: "buttons" }, ...buttons) : null);
  };

  const size = (b) => (b < 2 ** 20 ? `${Math.ceil(b / 1024)} KB` : b < 2 ** 30 ? `${Math.ceil(b / 2 ** 20)} MB` : `${(b / 2 ** 30).toFixed(b < 2 ** 34 ? 1 : 0)} GB`);
  const moment = (s) => new Date(s * 1000).toLocaleString(lang, { dateStyle: "medium", timeStyle: "short" });

  // While a person is choosing, or saving a key, what arrives does not redraw it.
  let choosing = false;
  const again = async () => { choosing = false; drawn = ""; await refresh(); };
  async function newKey(b) {
    const { key } = await call("/api/backup/key", {});
    choosing = true;
    const end = make("input", { maxlength: 12, autocomplete: "off", autocapitalize: "characters", spellcheck: false });
    const copy = button(t.key_copy, async () => { await navigator.clipboard.writeText(key); copy.textContent = t.key_copied; });
    copies.replaceChildren(make("h2", {}, t.key_title), make("p", {}, t.key_why),
      make("p", { class: "link" }, make("code", {}, key)),
      make("div", { class: "buttons" }, copy, button(t.key_file, async () => {
        const text = `${t.key_text(new Date().toLocaleDateString(lang, { dateStyle: "long" })).replace(/^/gm, "# ")}\n${key}\n`;
        const url = URL.createObjectURL(new Blob([text], { type: "text/plain" }));
        make("a", { href: url, download: "odiseus-backup-key.txt" }).click();
        setTimeout(() => URL.revokeObjectURL(url), 60000);
      })),
      make("label", {}, t.key_end, end),
      button(t.key_done, async () => { await call("/api/backup/key/keep", { end: end.value }); await (b.key && b.every !== "never" ? again() : choose(b)); }, "main"),
      make("div", { class: "buttons" }, button(t.cancel, again)));
  }
  async function choose(b) {
    const p = await call("/api/backup/places", {});
    choosing = true;
    const before = (d) => b?.folder.startsWith(`${d}/`) ?? false;
    const where = make("select", {},
      ...p.disks.map((d) => make("option", { value: d.path, selected: before(d.path) }, `${d.path} (${size(d.free)} ${t.will_free})`)),
      make("option", { value: "", selected: b?.own_disk && b.every !== "never" }, `${t.own_disk} (${size(p.own)} ${t.will_free})`));
    const every = make("select", {}, ...Object.entries(t.every).map(([value, text]) => make("option", { value, selected: value === b?.every }, text)));
    if (!b || b.every === "never") every.value = "day";
    const own = make("p", { class: "bad" }, t.copies_own);
    const warn = () => { own.hidden = where.value !== "" || every.value === "never"; };
    where.onchange = every.onchange = warn;
    warn();
    copies.replaceChildren(make("h2", {}, t.copies), make("label", {}, t.copies_where, where), own,
      make("label", {}, t.copies_every, every), make("p", { class: "soft" }, t.copies_night),
      button(t.copies_save, async () => { await call("/api/backup/every", { every: every.value, disk: where.value || null }); await again(); }, "main"),
      make("div", { class: "buttons" }, button(t.cancel, again)));
  }
  function photos(b, busy) {
    const p = b.photos, parts = [make("h3", {}, t.photos)];
    const bad = (text) => parts.push(make("p", { class: "bad" }, text));
    if (p.damaged) bad(t.photos_damaged);
    if (p.running) {
      const { done, total } = p.running;
      parts.push(make("p", {}, p.running.copied ? t.photos_ending : t.photos_running), total ? make("progress", { max: total, value: done }) : make("progress"));
      if (total) parts.push(make("p", {}, t.photos_done(size(done), size(total))));
      parts.push(make("p", { class: "soft" }, t.close_ok));
      if (!busy && !p.running.by_hand) parts.push(make("div", { class: "buttons" }, button(t.photos_stop, async () => { if (confirm(t.photos_sure)) { await call("/api/backup/photos/stop", {}); await refresh(); } })));
    } else if (p.last) parts.push(make("p", {}, t.photos_last(moment(p.last), size(p.size))));
    if (!b.key || b.every === "never") bad(p.last ? t.photos_off : t.photos_none);
    else {
      if (p.problem && !busy) { bad(t.photos_problem); parts.push(make("details", {}, make("summary", {}, t.details), make("pre", {}, p.problem))); }
      else if (!p.last && !p.running) parts.push(make("p", {}, t.photos_first));
      if (b.own_disk) bad(t.photos_own);
    }
    return parts;
  }
  function saved(s) {
    const b = s.backup;
    if (choosing) return;
    if (!b) return copies.replaceChildren();
    const parts = [make("h2", {}, t.copies)], buttons = [];
    if (!b.key) parts.push(make("p", { class: "bad" }, t.copies_none), make("p", {}, t.copies_why));
    else if (b.every === "never") parts.push(make("p", { class: "bad" }, t.copies_off));
    else {
      parts.push(make("p", {}, b.last ? `${t.copies_last} ${moment(b.last.at)} (${size(b.last.size)})` : t.copies_first));
      if (b.problem && !s.busy) parts.push(make("p", { class: "bad" }, b.last?.clean === false ? t.copies_odd : t.copies_problem), make("details", {}, make("summary", {}, t.details), make("pre", {}, b.problem)));
      else if (b.late) parts.push(make("p", { class: "bad" }, t.copies_late));
      parts.push(make("p", { class: "soft link" }, t.copies_at(t.every[b.every], b.folder, b.kept)));
      if (b.own_disk) parts.push(make("p", { class: "bad" }, t.copies_own));
      buttons.push(button(t.copies_now, want({ do: "save" })));
    }
    if (!b.key) buttons.push(button(t.copies_begin, () => newKey(b), "main"));
    else {
      buttons.push(button(t.copies_change, () => choose(b)), button(t.key_new, async () => { if (confirm(t.key_old)) await newKey(b); }));
      parts.push(make("p", { class: "soft" }, t.copies_back));
    }
    if (!s.busy) parts.push(make("div", { class: "buttons" }, ...buttons));
    if (b.photos) parts.push(...photos(b, s.busy));
    lost.hidden = !b.photos?.last;
    copies.replaceChildren(...parts);
  }
  // What is in the copies and not here. It has its own pace: what is typed is never redrawn.
  function rescue() {
    const zone = make("section", { class: "news" }), said = make("div", { "aria-live": "polite" }), list = make("ul");
    const words = make("input", { type: "search", autocomplete: "off", spellcheck: "false" }), old = make("input", { type: "checkbox" });
    let asked, later, wanted = null;
    const files = (l) => {
      const name = l.name?.split("/") ?? [], where = name.slice(0, -1).join("/");
      const more = [l.of, where, moment(l.at), size(l.size), l.old && t.back_version].filter(Boolean).join(", ");
      const take = (folder) => async () => {
        const path = folder ? l.folder : l.path;
        await sure(() => call("/api/back/hand", { copy: l.copy, path, folder }));
        wanted = path;
        await look();
        said.scrollIntoView({ block: "center" });
      };
      return make("li", { class: "found" }, make("p", {}, make("b", {}, name.at(-1) ?? t.back_photo), make("br"), make("span", { class: "soft" }, more)),
        make("div", { class: "buttons" }, button(t.back_take, take(false)), l.folder ? button(t.back_all(l.folder.split("/").at(-1)), take(true)) : null));
    };
    // The rest of a long list, a part at a time.
    function more(n, total) {
      if (n >= total) return;
      const end = make("li", { class: "soft" }, make("p", {}, t.back_more(n, total)), button(t.back_rest, async () => {
        const mine = turn;
        const { found } = await sure(() => call("/api/back/gone", { text: words.value, old: old.checked, skip: n }));
        if (mine !== turn) return;
        end.replaceWith(...found.items.map(files));
        if (found.items.length) more(n + found.items.length, found.total);
      }));
      list.append(end);
    }
    // An answer that comes late is of a search that nobody wants now.
    let turn = 0;
    async function look() {
      clearTimeout(asked);
      const mine = ++turn;
      let g;
      try {
        g = await call("/api/back/gone", { text: words.value, old: old.checked });
      } catch (e) {
        // The passkey can only be asked for with a touch.
        if (mine !== turn) return;
        if (e.message !== "again") throw e;
        first.hidden = tools.hidden = true;
        return said.replaceChildren(make("p", {}, t.again), make("div", { class: "buttons" }, button(t.back_see, async () => { await enter(); await look(); }, "main")));
      }
      if (mine !== turn) return;
      const h = g.handed, parts = [];
      if (g.running) {
        parts.push(make("p", {}, wanted ? t.back_taking : t.back_looking), make("progress"));
        asked = setTimeout(() => look().catch(() => {}), 1000);
      } else if (g.failed != null) parts.push(make("p", { class: "bad" }, t.back_failed), make("details", {}, make("summary", {}, t.details), make("pre", {}, g.failed)));
      else if (h) {
        const url = `/api/back/file/${h.id}`;
        parts.push(make("h3", {}, t.back_ready), make("p", { class: "link" }, `${h.name} (${size(h.size)})`));
        // Not every browser knows every kind of picture.
        if (/\.(jpe?g|png|gif|webp|avif|hei[cf])$/i.test(h.name)) parts.push(make("img", { src: url, alt: "", class: "seen", onerror: (e) => e.target.remove() }));
        parts.push(make("a", { class: "button main", href: url, download: h.name }, t.back_save), make("p", { class: "soft" }, t.back_then));
      }
      said.replaceChildren(...parts);
      // While something is taken out, the list stays as it was.
      if (g.running && wanted) return;
      const f = g.found, there = f.at != null;
      tools.hidden = !there;
      first.hidden = there || g.running;
      if (!there) return list.replaceChildren();
      made.textContent = `${t.back_at} ${moment(f.at)}`;
      list.replaceChildren(...f.items.map(files));
      if (!f.total) list.append(make("li", { class: "soft" }, words.value.trim() ? t.back_no_match : t.gone_none));
      else more(f.items.length, f.total);
    }
    const begin = async () => { wanted = null; await sure(() => call("/api/back/look", {})); await look(); };
    words.oninput = () => { clearTimeout(later); later = setTimeout(() => look().catch(() => {}), 300); };
    old.onchange = () => look().catch(() => {});
    const made = make("p", { class: "soft" });
    const first = make("div", { class: "buttons" }, button(t.back_look_gone, begin, "main"));
    const tools = make("div", { hidden: true }, make("label", {}, t.back_words, words), make("label", { class: "pick" }, old, t.back_old));
    const again = make("div", { class: "buttons" }, button(t.back_again, begin));
    tools.append(list, made, again);
    zone.append(make("details", { ontoggle: (e) => { if (e.target.open) look().catch(() => {}); else clearTimeout(asked); } }, make("summary", {}, make("h2", {}, t.gone_title)),
      make("p", {}, t.back_one_why), said, first, tools));
    return zone;
  }
  const lost = rescue();
  // The access away from home: what is missing for it, one step at a time.
  let thinking = false, shown = null, adding = false, reading = false;
  // Who may come in from outside, and what each one opens.
  function who(s) {
    const o = s.outside, parts = [];
    if (!o.who) return [make("progress")];
    const tell = (body) => async () => { await call("/api/outside/who", body); drawn = ""; await refresh(); };
    if (o.who.damaged) return [make("p", { class: "bad" }, t.who_damaged), make("div", { class: "buttons" }, button(t.who_over, async () => { if (confirm(t.who_over_sure)) await tell({ what: "startover" })(); }))];
    const pick = (p) => {
      thinking = "who";
      const boxes = [...apps.keys()].map((a) => [a, make("input", { type: "checkbox", checked: p.apps.includes(a) })]);
      tunnel.replaceChildren(make("h2", {}, t.who_pick), make("p", { class: "link" }, p.login ?? t.who_nobody), make("p", { class: "soft" }, t.who_pick_why),
        make("div", {}, ...boxes.map(([a, b]) => make("label", { class: "pick" }, b, capital(a)))),
        make("div", { class: "buttons" }, button(t.who_save, async () => {
          await tell({ what: "person", person: p.id, apps: boxes.filter(([, b]) => b.checked).map(([a]) => a) })();
          thinking = false; drawn = ""; await refresh();
        }), button(t.cancel, async () => { thinking = false; away(s); })));
    };
    for (const p of o.who.people) {
      const open = p.apps.filter((a) => apps.has(a)).map(capital).join(", ");
      parts.push(make("div", { class: "person" },
        make("p", {}, make("b", {}, p.mine ? t.who_you : p.login ?? t.who_nobody), make("br"),
          make("span", { class: "soft" }, p.mine ? t.who_all : open ? `${t.who_opens} ${open}` : t.who_none)),
        p.mine ? null : make("div", { class: "buttons" }, button(t.who_pick, async () => pick(p), open ? "" : "main")),
        make("ul", {}, ...p.devices.map((d) => make("li", { class: "row" },
          make("span", {}, d.name, make("br"), make("span", { class: d.blocked ? "bad" : "soft" }, d.blocked ? t.who_blocked : [d.system, d.online ? t.who_now : d.seen ? `${t.who_seen} ${moment(d.seen)}` : ""].filter(Boolean).join(", "))),
          button(d.blocked ? t.who_allow : t.who_block, async () => { if (d.blocked || confirm(t.who_block_sure)) await tell({ what: "device", device: d.id, blocked: !d.blocked })(); }))))));
    }
    const list = (all) => make("ol", {}, ...all.map((x) => make("li", {}, x)));
    const link = (url, label) => make("a", { class: "button", href: url, target: "_blank", rel: "noreferrer" }, label);
    // Whoever is added appears by itself while this is open.
    parts.push(make("details", { open: adding, ontoggle: (e) => { if (adding !== e.target.open) { adding = e.target.open; if (adding) refresh(); } } }, make("summary", {}, t.who_add),
      make("h3", {}, t.who_mine), list(t.who_mine_steps), picture(o.get),
      make("h3", {}, t.who_other), list(t.who_other_steps), link(o.invite, t.who_invite)));
    // Asked for when somebody looks.
    const came = make("ul");
    const look = async () => {
      const all = await call("/api/outside/visits", {});
      const app = (a) => (a === "_panel" ? t.visits_panel : capital(a));
      came.replaceChildren(...(all.length ? all.map((v) => make("li", { class: "row" },
        make("span", {}, `${v.name}, ${app(v.app)}`, make("br"),
          make("span", { class: v.refused ? "bad" : "soft" }, [moment(v.from), v.to - v.from > 59 && `${t.visits_to} ${moment(v.to)}`, v.refused && t.visits_no].filter(Boolean).join(" ")), make("br"),
          make("span", { class: "soft" }, v.person)))) : [make("li", { class: "soft" }, t.visits_none)]));
    };
    const failed = (e) => came.replaceChildren(make("li", { class: "bad" }, t[`e_${e.message}`] ?? t.e_failed));
    parts.push(make("details", { open: reading, ontoggle: (e) => { reading = e.target.open; if (reading) look().catch(failed); } }, make("summary", {}, t.visits), make("p", { class: "soft" }, t.visits_why), came));
    return parts;
  }
  function away(s) {
    // While somebody reads what will be done, nothing closes it.
    if (thinking === "who" && ["ready", "asking"].includes(s.outside?.stage) || thinking && !s.busy && !s.outside) return;
    thinking = false;
    const o = s.outside, parts = [make("h2", {}, t.away)], buttons = [];
    const say = (text, kind = "") => parts.push(make("p", { class: kind }, text));
    const steps = (all) => parts.push(make("ol", {}, ...all.map((x) => make("li", {}, x))));
    const site = (url, label, kind = "") => make("a", { class: `button ${kind}`, href: url, target: "_blank", rel: "noreferrer" }, label);
    const on = want({ do: "outside", on: true });
    if (!o) {
      say(t.away_why);
      buttons.push(button(t.away_look, async () => {
        thinking = true;
        tunnel.replaceChildren(make("h2", {}, t.away), make("ul", { class: "said" }, ...t.away_will.map((x) => make("li", {}, x))),
          button(t.confirm, on, "main"),
          make("div", { class: "buttons" }, button(t.cancel, async () => { thinking = false; away(s); })));
      }));
    } else {
      if (o.account) say(`${t.away_as} ${o.account}`, "soft link");
      if (o.stage === "ready") {
        if (!o.who?.damaged) say(t.away_ready);
        parts.push(...who(s));
        parts.push(make("details", {}, make("summary", {}, t.away_doubt), make("ul", { class: "said" }, ...t.away_doubts.map((x) => make("li", {}, x)))));
        if (o.expires != null) {
          say(t.away_key(Math.max(o.expires, 0)), o.expires < 30 ? "bad" : "soft");
          buttons.push(site(o.site, t.away_open));
        }
      } else if (o.stage === "approve") {
        parts.push(make("h3", {}, t.away_approve));
        steps(t.away_approve_steps(o.address));
        say(t.away_again, "soft");
        parts.push(site(o.site, t.away_open, "main"));
      } else if (o.stage === "signin" && o.link) {
        parts.push(make("h3", {}, t.away_sign));
        say(t.away_sign_why);
        if (shown?.of === o.link) parts.push(site(shown.link, t.away_open, "main"), picture(shown));
        else parts.push(make("div", {}, button(t.away_link, async () => { shown = { of: o.link, ...await call("/api/outside/link", {}) }; away(s); }, "main")));
      } else if (o.stage === "asking") parts.push(make("progress"));
      else if (o.stage === "signin") {
        say(t.away_wait);
        parts.push(make("progress"));
      } else if (o.stage === "offline") say(t.away_offline, "bad");
      else {
        say(t.away_stopped, "bad");
        buttons.push(button(t.away_on, on));
      }
      buttons.push(button(t.away_off, async () => { if (confirm(t.away_off_sure)) await want({ do: "outside", on: false })(); }));
    }
    if (s.busy && (!o || o.stage === "stopped")) parts.push(make("p", { class: "soft" }, t.e_busy));
    else if (!s.busy) parts.push(make("div", { class: "buttons" }, ...buttons));
    tunnel.replaceChildren(...parts);
  }
  // A new server: everything comes back from a backup.
  async function back() {
    const b = await call("/api/backup/found", {});
    const again = async () => { drawn = ""; await refresh(); };
    if (!b.found.length) return news.replaceChildren(make("h1", {}, t.had), make("p", { class: "bad" }, t.back_none), make("div", { class: "buttons" }, button(t.look, back), button(t.cancel, again)));
    const date = (m) => new Date(...[[0, 4], [4, 6], [6, 8], [9, 11], [11, 13]].map(([a, z], i) => Number(m.slice(a, z)) - (i === 1)));
    const which = make("select", {}, ...b.found.map((f) => make("option", { value: f.file }, `${moment(date(f.made) / 1000)} (${size(f.size)}${f.photos ? `, ${t.back_photos}` : ""})`)));
    const films = make("select", {}, make("option", { value: "" }, `${t.own_disk} (${size(b.own)} ${t.will_free})`),
      ...b.disks.map((d) => make("option", { value: d.path }, `${d.path} (${size(d.free)} ${t.will_free})`)));
    const key = make("textarea", { rows: 4, autocomplete: "off", autocapitalize: "characters", spellcheck: false });
    const line = make("code", {});
    const alone = make("p", { class: "bad" }, t.back_alone);
    const show = () => {
      line.textContent = `sudo odiseus restore ${which.value} --data-root ${films.value || "/srv/odiseus/data"}`;
      alone.hidden = b.found.find((f) => f.file === which.value).photos;
    };
    which.onchange = films.onchange = show;
    show();
    news.replaceChildren(make("h1", {}, t.back_look), make("p", {}, t.back_what), make("label", {}, t.back_which, which), alone, make("label", {}, t.back_films, films),
      make("label", {}, t.back_key, key), make("p", { class: "soft" }, t.back_key_why), make("p", { class: "soft" }, t.back_time), make("p", { class: "link" }, line),
      make("div", {}, button(t.back_go, async () => {
        const ask = () => call("/api/backup/bring", { file: which.value, disk: films.value || null, key: key.value });
        // Finding the key takes time, and what is written here must not be lost.
        await sure(ask);
        key.value = "";
        seen = true;
        await again();
      }, "main")),
      make("div", { class: "buttons" }, button(t.cancel, again)));
  }
  // The packages that are not here yet: what installing one would do, and a yes.
  function install(s) {
    const ask = (name, disk) => async () => { asked = name; await want({ do: "plan", package: name, disk })(); };
    const p = s.plan, first = !apps.size;
    if (!asked || p?.package !== asked) {
      const parts = s.offers.flatMap((name) => [make(first ? "h1" : "h3", {}, t.packages[name].title), make("p", {}, t.packages[name].why),
        s.tight?.[name] ? make("p", { class: "bad" }, t.tight(s.tight[name]))
          : make("div", { class: "buttons" }, button(t.install_look, ask(name, null), first ? "main" : undefined))]);
      if (first) parts.push(make("h2", {}, t.had), make("p", {}, t.back_why), make("div", { class: "buttons" }, button(t.back_look, back)));
      return first || !parts.length ? parts : [make("h2", {}, t.more), ...parts];
    }
    const small = p.free < p.needed, about = t.packages[asked], mine = p.apps.filter((a) => !t.parts[a]);
    const pick = make("select", { onchange: () => run(pick, ask(asked, pick.value || null)) },
      make("option", { value: "" }, t.own_disk),
      ...p.disks.map((d) => make("option", { value: d.path, selected: d.path === p.folder }, `${d.path} (${size(d.free)} ${t.will_free})`)));
    // With apps, the folder of the data is chosen already.
    const other = first && p.disks.some((d) => d.path === p.folder);
    const stop = p.problems.length > 0;
    return [
      make(first ? "h1" : "h2", {}, t.will), make("p", {}, t.will_apps(mine.length), " ", make("b", {}, mine.map(capital).join(", ")), "."),
      first ? null : make("p", {}, t.will_stay),
      p.docker ? null : make("p", {}, t.will_docker),
      first && p.disks.length ? make("label", {}, about.ask, pick) : null,
      make("p", {}, `${about.where} `, make("b", {}, p.folder), ` (${size(p.free)} ${t.will_free}). `, first ? t.where_why : ""),
      small ? make("p", { class: "bad" }, t.no_space(size(p.free), size(p.needed))) : null,
      stop && !small ? make("p", { class: "bad" }, t.prevented) : null,
      stop && !small ? make("ul", {}, ...p.problems.map((x) => make("li", {}, x))) : null,
      stop ? null : make("p", { class: "soft" }, t.will_time),
      stop ? null : make("div", {}, button(t.confirm, want({ do: "install", package: asked, disk: other ? p.folder : null }), "main")),
      make("div", { class: "buttons" }, button(t.cancel, async () => { asked = false; drawn = ""; await refresh(); })),
    ].filter(Boolean);
  }

  function draw(s) {
    saved(s);
    if (apps.size) away(s);
    // Once: after that it redraws itself.
    if (apps.size && !warned.firstChild) warned.append(notices(s.notices));
    // After a look that failed, the one before says nothing about now.
    const r = s.look_failed == null && !(s.old && !s.busy) ? s.report : null, parts = [];
    if (s.busy) {
      const step = s.looking || s.taking ? null : s.work?.step;
      parts.push(make("h1", {}, s.looking ? t.looking : s.taking ? t.back_taking : t.doing[s.work?.order.do] ?? t.doing.other));
      parts.push(step ? make("progress", { max: step.of, value: step.at }) : make("progress"));
      if (step) parts.push(make("p", {}, t.step({ ...step, about: nameOf(step.about) })));
      if (!s.looking) parts.push(make("p", { class: "soft" }, t.close_ok));
    } else {
      // Solved since the last look, on the website of the tunnel.
      const away = !s.outside || s.outside.stage === "ready" && !(s.outside.expires < 30 && s.outside.expires != null);
      const bad = (r?.matters ?? []).filter((m) => !(away && m.kind === "outside"));
      parts.push(make(apps.size ? "h1" : "h2", { class: !r || bad.length ? "warn" : "good" }, !r ? (s.looked ? t.unsure : t.never) : bad.length ? t.some_bad(bad.length) : t.all_good));
      if (s.work && (seen || (s.work.recent && s.work.state !== "done"))) parts.push(make("p", { class: s.work.state === "done" ? "soft" : "bad" }, s.work.state === "done" ? t.work_done : bad.length || !r ? t.work_failed : t.work_failed_fine));
      if (s.look_failed != null) parts.push(make("p", { class: "bad" }, t.look_failed));
      parts.push(make("ul", {}, ...bad.map(matter)));
      if (bad.some((m) => m.action.do === "repair")) {
        if (bad.some((m) => m.action.do === "decide")) parts.push(make("p", {}, t.decide_first));
        else parts.push(make("div", {}, button(t.repair, want({ do: "repair" }), "main"), make("p", { class: "soft" }, t.repair_why)));
      }
      if (r?.manual.length) parts.push(make("h2", {}, t.yours), make("p", { class: "soft" }, t.yours_why),
        make("ul", {}, ...r.manual.map((id) => make("li", { class: "row" }, make("span", {}, id), button(t.release, want({ do: "release", id }))))));
      const when = s.looked && moment(s.looked);
      parts.push(make("div", { class: "buttons" }, button(t.look, want({ do: "look" }))));
      if (when) parts.push(make("p", { class: "soft" }, `${t.looked} ${when}`));
      // As in the terminal, with its own titles.
      const list = (title, lines) => (lines?.length ? [title, ...lines.map((l) => `  ${l}`), ""] : []);
      const said = [
        ...(s.look_failed != null ? [s.look_failed] : []),
        ...(s.work && s.work.state !== "done" && (seen || s.work.recent) ? [s.work.said] : []),
        ...(bad.length ? [...list("Checked:", r.checked), ...list("Probable cause (a guess, not checked):", r.guesses), ...list("What to do:", r.to_do)] : []),
      ].join("\n").trim();
      if (said) parts.push(make("details", {}, make("summary", {}, t.details), make("pre", {}, said)));
    }
    box.replaceChildren(...parts);
    const extra = [];
    if (!s.busy && !(r?.matters ?? []).some((m) => m.kind === "update")) {
      for (const name of new Set(s.updates.map((u) => u.package))) {
        const mine = s.updates.filter((u) => u.package === name);
        extra.push(make("h2", {}, t.update_title(mine.length)),
          make("ul", {}, ...mine.map((u) => make("li", {}, make("b", {}, capital(u.app)), make("br"), make("span", { class: "soft" }, `${u.from} → ${u.to}`)))),
          make("p", { class: "soft" }, t.update_why),
          button(t.update_all, async () => { if (confirm(t.update_sure)) await want({ do: "update", package: name })(); }, "main"));
      }
    }
    if (!s.busy) extra.push(...install(s));
    news.replaceChildren(...extra);
    // New apps are here: the page is another one now.
    if (!s.busy && ["install", "bring"].includes(s.work?.order.do) && s.work.state === "done" && seen) return void start();
    turns.replaceChildren(...(s.busy ? [] : [...apps.keys()].map((name) => {
      const off = new Map(r?.apps ?? []).get(name) === "off";
      return make("li", { class: "row" }, make("span", {}, capital(name)), button(off ? t.app_on : t.app_off, async () => {
        if (off || confirm(t.off_sure(capital(name), (s.users[name] ?? []).map(capital).join(", ")))) await want({ do: off ? "start" : "stop", app: name })();
      }));
    })));
    const states = new Map(r?.apps ?? []);
    for (const [name, app] of apps) {
      const state = states.get(name);
      if (!state) {
        app.className = "app";
        app.querySelector("small").textContent = "";
        continue;
      }
      app.className = `app ${state}`;
      app.querySelector("small").textContent = t.states[state];
    }
  }

  async function refresh() {
    clearTimeout(clock);
    let s;
    try {
      s = await call("/api/state");
      if (s.old && !tired) {
        // Once: if it cannot even begin, a person has to ask again.
        tired = true;
        await call("/api/do", { do: "look" }).then(() => { tired = false; }, (e) => { if (e.message === "enter") throw e; });
        s = await call("/api/state");
      }
    } catch (e) {
      if (e.message === "enter") return start();
      s = null;
    }
    if (!box.isConnected && drawn) return;
    if (s?.busy && s.work?.state === "running") seen = true;
    const now = JSON.stringify(s);
    if (now !== drawn) {
      drawn = now;
      if (s) draw(s);
      else box.replaceChildren(make("p", { class: "bad", role: "alert" }, t.e_net), button(t.look, refresh));
    }
    if (!s || s.busy || s.backup?.photos?.running || s.backup?.photos?.soon || (s.outside && (s.outside.stage !== "ready" || !s.outside.who || adding))) clock = setTimeout(refresh, s?.busy || s?.outside?.stage === "asking" ? 1000 : 5000);
  }
  return { box, news, turns, copies, lost, tunnel, notices: warned, refresh };
}

// Notices on this device when the data is not safe.
function notices(list) {
  const box = make("section", {}), able = "serviceWorker" in navigator && "PushManager" in window && "Notification" in window;
  const apple = /iPhone|iPad/.test(navigator.userAgent) || navigator.platform === "MacIntel" && navigator.maxTouchPoints > 1;
  let tried = false;
  const again = async () => draw((await call("/api/state")).notices);
  const worker = () => navigator.serviceWorker.register("/sw.js").then(() => navigator.serviceWorker.ready);
  const named = async (to) => [...new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(to.endpoint)))].slice(0, 8).map((b) => b.toString(16).padStart(2, "0")).join("");
  const on = async () => {
    // Asked with the touch itself, or an iPhone refuses.
    if (await Notification.requestPermission() !== "granted") throw new Refused("no_permission");
    const { key } = await call("/api/notices/key", {});
    const { pushManager } = await worker();
    // Of an earlier server, or one that its service does not know any more.
    await (await pushManager.getSubscription())?.unsubscribe();
    let to;
    try { to = await pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: bytes(key) }); } catch (e) { console.error(e); throw new Refused("notices"); }
    const { endpoint, keys } = to.toJSON();
    await call("/api/notices/on", { name: guessName(), lang, to: { endpoint, keys } });
    tried = true;
    await again();
  };
  async function draw(all) {
    const to = able ? await navigator.serviceWorker.getRegistration().then((r) => r?.pushManager.getSubscription()).catch(() => null) : null;
    const me = to && Notification.permission === "granted" ? await named(to) : "", here = all.some((d) => d.id === me);
    box.replaceChildren(make("h2", {}, t.notices), make("p", {}, t.notices_why),
      all.length ? make("ul", {}, ...all.map((d) => make("li", { class: "row" },
        make("span", {}, d.name, make("br"), make("span", { class: "soft" }, d.id === me ? t.notices_here : `${t.added} ${day(d.added)}`)),
        button(t.remove, async () => {
          await call("/api/notices/off", { id: d.id });
          if (d.id === me) await to.unsubscribe();
          await again();
        })))) : "",
      here ? (tried ? make("p", { class: "soft" }, t.notices_try) : "")
        : able ? make("div", {}, button(t.notices_on, on))
          : apple ? make("div", {}, make("p", {}, t.notices_apple), make("ol", {}, ...t.notices_apple_steps.map((x) => make("li", {}, x))))
            : make("p", { class: "soft" }, t.notices_unable));
  }
  draw(list).catch(console.error);
  return box;
}

// Where each app is offered by who makes it.
const stores = {
  immich: [["iPhone", "https://apps.apple.com/app/id1613945652"], ["Android", "https://play.google.com/store/apps/details?id=app.alextran.immich"]],
  opencloud: [["iPhone", "https://apps.apple.com/app/id6743121005"], ["Android", "https://play.google.com/store/apps/details?id=eu.opencloud.android"]],
  computer: [["Windows", "https://apps.microsoft.com/detail/9pbx43hcmldq"], ["Mac, Linux", "https://opencloud.eu/en/product/download-apps"]],
};

function connect(apps) {
  const immich = apps.find((a) => a.name === "immich"), files = apps.find((a) => a.name === "opencloud");
  const guide = (title, steps, app, note, kind, from) => make("details", { class: "in" }, make("summary", {}, title),
    make("ol", {}, ...steps.map((x) => make("li", {}, x))),
    make("div", { class: "buttons" }, ...(stores[from] ?? []).map(([name, url]) => make("a", { class: "button", href: url, target: "_blank", rel: "noreferrer" }, name)),
      from ? button(t.copy, async (b) => { await navigator.clipboard.writeText(app.url); b.textContent = t.copied; }) : null),
    note ? make("p", { class: kind }, note) : null);
  if (!immich && !files) return null;
  return make("details", {}, make("summary", {}, t.connect), make("p", {}, t.connect_where), make("p", {}, t.connect_mine),
    immich ? guide(t.phone, t.phone_steps(immich.url, "admin@odiseus.local"), immich, t.phone_warn, "bad", "immich") : null,
    files ? guide(t.files_phone, t.files_phone_steps(files.url), files, t.files_phone_note, "soft", "opencloud") : null,
    files ? guide(t.files_computer, t.files_computer_steps(files.url), files, t.files_computer_note, "soft", "computer") : null,
    files ? guide(t.files_family, t.files_family_steps(files.url), files) : null);
}

function home(s) {
  const apps = new Map(s.apps.map((a) => [a.name, make("a", { class: "app", href: a.url }, make("span", {}, capital(a.name)), make("small"))]));
  const how = status(apps);
  const device = (d) => make("li", { class: "row" },
    make("span", {}, d.name, make("br"), make("span", { class: "soft" }, `${t.added} ${day(d.added)}, ${t.used} ${day(d.used)}`)),
    button(t.remove, async () => {
      if (!confirm(t.remove_sure)) return;
      await call("/api/device/remove", { id: d.id });
      await start();
    }));
  // Gone from the page as soon as it is not needed.
  const secret = make("div");
  let hiding;
  const hide = () => { clearTimeout(hiding); secret.replaceChildren(); };
  addEventListener("visibilitychange", () => { if (document.hidden) hide(); });
  const password = button(t.password, async () => {
    const { user, password, mail } = await call("/api/password", {});
    secret.replaceChildren(make("p", { class: "soft" }, t.password_why),
      make("p", {}, `${t.user}: `, make("code", {}, user), make("br"), ...(mail ? [`${t.user} (Immich): `, make("code", {}, mail), make("br")] : []), `${t.pass}: `, make("code", {}, password)),
      button(t.hide, hide));
    clearTimeout(hiding);
    hiding = setTimeout(hide, 60000);
  });
  show(
    s.apps.length ? how.box : how.news,
    s.apps.length ? how.news : how.box,
    make("section", {}, make("h2", {}, t.apps), s.apps.length
      ? make("div", {}, make("div", { class: "apps" }, ...apps.values()),
        make("details", {}, make("summary", {}, t.app_manage), how.turns), connect(s.apps), make("div", {}, password), secret)
      : make("p", {}, t.no_apps)),
    how.tunnel, how.copies, how.lost, s.apps.length ? how.notices : null,
    make("section", {}, make("h2", {}, t.devices), make("ul", {}, ...s.devices.map(device)),
      make("div", { class: "buttons" },
        button(t.add_other, async () => otherPage(await call("/api/device/link", {}))),
        button(t.add_here, async () => { await addDevice(guessName()); await start(); })),
      make("p", { class: s.codes < 3 ? "bad" : "soft" }, `${t.codes_left} ${s.codes}`),
      make("p", {}, button(t.new_codes, async () => {
        if (confirm(t.new_codes_sure)) codesPage((await call("/api/codes", {})).codes);
      })),
      make("div", { class: "buttons" },
        button(t.leave, async () => { await call("/api/leave", { all: false }); await start(); }),
        button(t.leave_all, async () => { await call("/api/leave", { all: true }); await start(); }))),
    make("p", { class: "soft" }, `Odiseus ${s.version}`));
  how.refresh();
}

async function start() {
  const link = new URLSearchParams(location.hash.slice(1)).get("link");
  if (link) {
    // Out of the address bar and of the history.
    history.replaceState(null, "", "/");
    return addPage(link);
  }
  try {
    const s = await call("/api/look");
    if (s.entered) home(s);
    else if (s.ready) enterPage();
    else show(make("section", {}, make("h1", {}, t.not_ready), make("p", {}, t.not_ready_why), command()));
  } catch (e) {
    show(make("section", {}, make("p", { class: "bad", role: "alert" }, t[`e_${e.message}`] ?? t.e_failed)));
  }
}
addEventListener("hashchange", start);
start();
