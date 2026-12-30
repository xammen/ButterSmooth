# ButterSmooth, en français

<p><picture><source media="(prefers-reduced-motion: reduce)" srcset="images/hero.jpg"><img src="images/hero.webp" width="100%" alt="le bouton démarrer vu de très près : une plaquette de beurre en pixels, à moitié sortie de son papier bleu"></picture></p>

une nouvelle barre pour Windows 11, avec le menu démarrer, alt+tab, ta musique, tes mails et ta journée.
un seul fichier de 19 Mo, écrit en rust. le bouton démarrer est une plaquette de beurre.

<p><picture><source media="(prefers-reduced-motion: reduce)" srcset="images/update.jpg"><img src="images/update.webp" width="100%" alt="une mise à jour est arrivée : une plaquette encore emballée attend au bout de la barre"></picture></p>

ça, c'est une mise à jour, btw. elle arrive en colis au bout de la barre et elle attend que tu l'ouvres.

<p><picture><source media="(prefers-reduced-motion: reduce)" srcset="images/alttab.jpg"><img src="images/alttab.webp" width="100%" alt="alt+tab : les fenêtres ouvertes en direct, celle qui est choisie dans un cadre blanc"></picture></p>

et ça, c'est alt+tab. tes fenêtres sont là direct, en live, les dernières utilisées en plus grand, et elles s'alignent aussi dans la barre. si tu préfères celui de Windows, tu peux le garder.

l'appli est entièrement en français. ici t'as l'essentiel, [la page en anglais](../README.md) a tous les détails.

> **c'est encore jeune.** ça fait gaffe à ta barre des tâches, mais ça n'a tourné que sur une seule version de Windows 11 (la 26300). attends-toi à des trucs mal finis.

## l'installer

il te faut Windows 11 sur un pc 64 bits (x64). pas besoin d'être admin.

1. prends `ButterSmooth.exe` dans la [dernière version](https://github.com/xammen/ButterSmooth/releases/latest) et ouvre-le.
2. Windows va sûrement afficher « Windows a protégé votre ordinateur ». clique sur *Informations complémentaires*, puis *Exécuter quand même*. le fichier n'est pas signé, parce qu'un certificat se paie tous les ans et que le projet est gratuit. Windows ne dit pas qu'il a trouvé un problème, il dit qu'il ne sait pas qui a fait le fichier. si Smart App Control est activé, il bloque sans te laisser le choix.
3. tu veux le garder ? clic droit sur la barre, ouvre les réglages, puis **Installer** dans *Général*. tu pourras supprimer le téléchargement une fois le pc redémarré.

juste pour voir : `.\ButterSmooth.exe --try` met la barre à côté de celle de Windows, sans rien cacher et sans te prendre un seul raccourci.

## retrouver ta barre des tâches

- clic droit sur la barre, *Quitter*, et elle revient direct.
- pour tout virer : *Applications installées* dans les paramètres de Windows.
- si ça plante, un deuxième processus minuscule, dont c'est le seul boulot, la remet en place. et si même ça rate : `ButterSmooth.exe --restore`.

## ce qu'il faut pour certains trucs

- **Spotify** : la recherche et les playlists demandent un compte Premium et une appli gratuite à créer chez Spotify, c'est guidé. sans ça, lecture, pause et suivant marchent quand même.
- **YouTube Music** : une petite extension à ajouter toi-même à ton navigateur, là aussi avec un guide.
- **mails** : un mot de passe d'application pour Gmail, iCloud et Yahoo. pour Proton, il faut une offre payante et Proton Mail Bridge. Outlook.com et Microsoft 365, ça ne marche pas.

## vie privée

pas de compte, pas de pistage, pas de serveur à moi. au départ, la seule chose qui sort c'est une question à GitHub : « y a une nouvelle version ? ». ça se coupe dans *À propos*.
le reste ne va sur internet que si tu l'actives. ce que tu copies, tes fichiers et tes notifications ne quittent jamais ton pc.

## un bug ?

y en a sûrement, franchement. dans les réglages, *À propos → Signaler un bug*. tu racontes ce qui s'est passé, et l'appli ajoute les détails techniques (versions, écrans, thème, ce genre de trucs).
tu vois tout avant et tu peux les enlever. y a ni ton nom, ni tes fichiers, ni tes messages, ni les titres de tes fenêtres.

ensuite ton navigateur ouvre la page GitHub déjà remplie, et rien ne part tant que t'as pas validé là-bas. il te faut un compte GitHub, et tout le monde peut lire les signalements.

## d'où ça vient

au départ, ButterSmooth est un fork de [Smooth](https://github.com/fursonek/smooth), de [fursonek](https://github.com/fursonek), sous GPL-3.0 aussi. une bonne partie du moteur, c'est encore son boulot, donc un énorme merci.
les autres mercis sont sur [la page en anglais](../README.md#thanks).

## la licence

prends le code, prends les idées, dis juste d'où ça vient. et trouve-toi un autre nom, btw : le nom et la plaquette de beurre sont à nous. la version longue est dans [NOTICE](../NOTICE.md) (en anglais).

le code est sous [GNU GPL, version 3](../LICENSE). les images de ces pages ont [leur propre licence](images/LICENSE.md).
