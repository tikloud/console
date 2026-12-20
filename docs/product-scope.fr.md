# Périmètre produit

**Français** | [English](product-scope.md)

## Objet

`console.tikloud.org` est l'application web cliente de Ti Kloud. Ti Kloud est un
fournisseur de cloud PaaS managé basé à La Réunion. La Console permet aux
clients de gérer leurs **organisations, membres, projets et ressources PaaS**
sans avoir à comprendre ni exploiter OpenStack.

Ce document décrit le produit Console et ses frontières. Le contexte produit
global Ti Kloud, la tenancy et les objectifs de sécurité se trouvent dans
[`tikloud/tikloud`](https://github.com/tikloud/tikloud#documentation).

## Statut produit

Conception uniquement. Il n'existe encore ni code de la Console, ni déploiement,
ni site public. Le catalogue PaaS managé de lancement, les tarifs, les offres et
la disponibilité ne sont pas annoncés. La facturation est une phase ultérieure.

## Utilisateurs

| Utilisateur | Besoins |
|---|---|
| **Titulaire d'un compte Ti Kloud** | S'inscrire, vérifier son e-mail, se connecter en sécurité, gérer profil/sécurité/langue et changer d'organisation |
| **Propriétaire d'organisation** | Créer l'organisation, gérer propriétaires/admins/membres, créer des projets et les paramètres de l'organisation ; facturation plus tard |
| **Administrateur d'organisation** | Inviter/gérer les membres, gérer les projets et leurs accès, consulter l'activité de l'organisation |
| **Mainteneur de projet** | Gérer les membres, quotas/ressources, déploiements et opérations du projet |
| **Développeur de projet** | Déployer et exploiter applications/bases autorisées par son rôle, suivre opérations et erreurs |
| **Lecteur / partie prenante** | Consulter vue d'ensemble, ressources, consommation et état des opérations sans modifier |
| **Rôle facturation (ultérieur)** | Consulter factures, moyens de paiement et consommation de l'organisation |

Une personne peut appartenir à plusieurs organisations et basculer entre elles.
Les rôles sont appliqués côté serveur par le plan de contrôle ; l'interface ne
fait que refléter les actions disponibles.

## Parcours principaux

### 1. Compte et onboarding

- Créer un compte Ti Kloud avec e-mail/mot de passe (vérification d'e-mail
  obligatoire).
- Se connecter, se déconnecter, réinitialiser/changer le mot de passe ; MFA et
  SSO d'organisation sont des phases ultérieures.
- Choisir la langue (`fr` par défaut, `en`) et ses préférences régionales.
- Après inscription : créer une organisation, accepter une invitation ou arriver
  sur un sélecteur organisation/projet si déjà membre.

### 2. Organisations et membres

- Créer une organisation (nom, slug), voir ses organisations, changer
  d'organisation active.
- Inviter des membres par e-mail avec un rôle d'organisation et un accès projet
  optionnel.
- Accepter/refuser les invitations ; renvoyer/révoquer les invitations en attente
  avant expiration.
- Voir/modifier/retirer des membres et rôles ; transférer la propriété ; quitter
  l'organisation.
- Paramètres d'organisation : nom/slug, langue par défaut, zone sensible.
- Activité/audit d'organisation visible selon le rôle.

### 3. Projets

- Créer un projet dans l'organisation active (nom, slug, description).
- Changer de projet ; voir la vue d'ensemble et les opérations récentes.
- Gérer les membres et rôles d'accès du projet.
- Voir les quotas et résumés de consommation ; demander une augmentation de
  quota (workflow ultérieur ou contact support au départ).
- Supprimer un projet avec confirmation explicite et nettoyage asynchrone.

### 4. Ressources PaaS managées

Le catalogue de lancement est en cours de définition. La Console est pensée
autour de ressources PaaS de haut niveau, avec des types candidats :

- **Applications/conteneurs** — déployer depuis une source/configuration
  supportée, voir releases/état/domaines, redémarrer/arrêter/supprimer,
  consulter l'historique des opérations.
- **Bases de données managées** — créer une instance d'un moteur, voir les
  informations de connexion, l'état et l'offre ; actions de cycle de vie prises
  en charge par le service choisi.

Avant implémentation, chaque entrée du catalogue doit être approuvée avec
limites, offres, sauvegardes, versions supportées et tarif/disponibilité (ou
« tarif non annoncé »). Les ressources OpenStack brutes (flavors, images,
réseaux, volumes, key pairs) ne sont pas les objets principaux de la Console.

### 5. Opérations

- Chaque action longue crée une opération avec état, cible, acteur, horodatage,
  chronologie, erreurs assainies et identifiants de requête/opération.
- Les clients peuvent lister les opérations d'un projet, filtrer par
  état/ressource et voir le détail.
- Une opération en échec explique ce qui a échoué et la suite à donner ; elle
  n'expose jamais d'identifiants ni de corps fournisseur bruts.

### 6. Consommation et quotas

- Afficher la consommation des quotas du projet et les limites actuelles dans
  des unités compréhensibles.
- Les relevés de consommation sont conçus pour alimenter une future phase de
  facturation ; pendant le MVP, ils peuvent être indicatifs et doivent être
  étiquetés comme tels.
- Aucune affirmation de tarif ou de facture avant l'existence de la
  facturation.

### 7. Facturation (phase ultérieure)

Lorsque ce sera conçu : offres/abonnements, moyens de paiement, factures,
consommation facturée, contacts de facturation et notifications. D'ici là, la
Console ne doit pas afficher de fausses pages de facturation, de promesse de
gratuité définitive ni de formulaire de paiement. Une organisation peut être
prise en charge manuellement par l'équipe Ti Kloud avant la facturation
self-service.

## Périmètre de la première version

### Inclus

- Inscription/connexion/déconnexion au compte Ti Kloud, vérification d'e-mail,
  réinitialisation de mot de passe et changement de langue.
- Création/bascule d'organisation, membres, invitations et rôles.
- Création/bascule de projet, membres/accès projet, vue d'ensemble,
  quotas/consommation et opérations.
- Premier(s) type(s) de ressource PaaS managée approuvé(s), avec création,
  lecture, actions de cycle de vie et suivi d'opérations.
- Interface et e-mails transactionnels en français et en anglais.
- Vues d'audit/historique adaptées au rôle.
- Pages responsives, accessibles, rendues serveur avec amélioration progressive.

### Non inclus

- Facturation/paiement/factures (phase ultérieure).
- SSO/SAML/OIDC d'organisation et provisioning SCIM (phase ultérieure).
- Tableau de bord OpenStack brut ou connexion avec des identifiants Keystone.
- Gestion des utilisateurs d'infrastructure (domaines, projets, rôles et
  politiques Keystone).
- Compatibilité avec les plugins Horizon.
- Création de ressources d'infrastructure arbitraires (routeurs, volumes,
  flavors) comme fonctionnalités principales.
- Gestion de jetons d'API publique Ti Kloud pour l'automatisation (future API
  de plateforme).
- Choix de plusieurs régions avant leur existence.
- Édition collaborative en temps réel.

## Principes

1. **L'intention client avant le vocabulaire infrastructure.** Utiliser les
   termes Ti Kloud (organisation, projet, application, base de données,
   opération, quota) et traduire les états techniques en libellés clairs.
2. **OpenStack reste derrière la plateforme.** La Console appelle le plan de
   contrôle ; aucun jeton/identifiant OpenStack dans le navigateur ou les
   requêtes visibles du navigateur.
3. **Bilingue avec le français d'abord.** Le français est l'expérience par
   défaut ; l'anglais est disponible partout côté client. Aucun écran ni e-mail
   n'est livré dans une seule langue.
4. **Statut honnête.** Les capacités `prévues` / `bêta` sont étiquetées ; les
   opérations montrent leur état réel et leurs erreurs.
5. **Moindre privilège et tenancy explicite.** Chaque page/action est limitée à
   une organisation/projet et vérifiée côté backend.
6. **Simple d'abord.** Parcours rendus serveur avec formulaires et navigation
   claire avant l'interactivité riche. Formulaires/liens fonctionnent sans
   JavaScript lorsque c'est possible.
7. **Accessible et rapide.** WCAG 2.2 AA et budgets de performance documentés
   font partie de la définition de « terminé ».

## Critères de succès de la première version

- Un nouvel utilisateur peut s'inscrire, vérifier son e-mail, créer une
  organisation, créer un projet et inviter un membre en français ou en anglais.
- L'application des rôles est visible et testée : un lecteur ne peut pas muter,
  un développeur ne gère pas les membres de l'organisation, le dernier
  propriétaire ne peut être retiré.
- Un utilisateur autorisé peut provisionner et suivre le cycle de vie de la
  première ressource PaaS, avec des états en attente/réussi/échec corrects et
  des identifiants de requête.
- Les tentatives d'accès entre organisations/projets sont refusées et testées.
- Sessions, CSRF, réinitialisation de mot de passe et gestion des secrets
  passent la revue de sécurité.
- Toutes les chaînes/e-mails clients existent en français et en anglais.
- Aucune affirmation non vérifiée de facturation, SLA, certification ou
  disponibilité n'apparaît.

## Décisions produit ouvertes

- Types exacts de ressources PaaS de lancement, noms et parcours de
  configuration.
- Noms de rôles/matrice de permissions (voir la doc tenancy globale).
- Les admins d'organisation sont-ils implicitement mainteneurs de tous les
  projets ?
- Unités de quota et processus de demande d'augmentation.
- Durée d'expiration des invitations et règles de capture de domaine.
- Fournisseur d'identité/e-mails et service d'e-mail transactionnel.
- Accès support/contact dans la Console et existence éventuelle d'une vue
  impersonnelle du staff (auditée, jamais silencieuse).
- Quelles données de consommation afficher avant la facturation.
- Liens légaux (CGU, confidentialité, DPA) et texte de consentement à
  l'inscription.
