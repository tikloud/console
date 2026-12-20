# Console Ti Kloud

[English](README.md) | **Français**

**`console.tikloud.org`** est l'application web Ti Kloud prévue pour permettre
aux clients de gérer leurs **organisations, membres, projets et ressources
PaaS**.

> **Statut : conception.** Ce dépôt contient uniquement de la documentation. Il
> n'existe encore ni code de la Console, ni schéma de base de données, ni
> configuration de build, ni déploiement, ni site `console.tikloud.org`. La
> conception doit valider le spike de compatibilité décrit dans
> [`docs/development.md`](docs/development.md) avant le début de
> l'implémentation.

## Contexte produit

Ti Kloud est un **fournisseur de cloud PaaS managé basé à La Réunion**. Les
clients utilisent Ti Kloud via la Console et la future API de plateforme ; ils
ne reçoivent pas d'identifiants OpenStack et ne gèrent pas directement les
ressources OpenStack brutes.

La Console est :

- une application web SaaS multi-tenant pour les **comptes Ti Kloud** ;
- l'endroit où créer des organisations, inviter des membres, attribuer des
  rôles, créer et changer de projet, consulter quotas/consommation et
  déployer/gérer les ressources PaaS ;
- **bilingue français + anglais**, avec le français par défaut pour les clients ;
- adossée au **plan de contrôle / API de plateforme Ti Kloud** pour le
  provisioning, la tenancy, les quotas, les opérations et l'accès à OpenStack ;
- construite sur la pile Rust prévue : **Tokio, Axum, Topcoat et Toasty**.

La Console n'est **pas** un clone de Horizon, ni un tableau de bord OpenStack
brut, ni un écran de connexion Keystone, ni le plan de contrôle lui-même, ni un
produit de facturation dans sa première version. La facturation est une phase
ultérieure.

## Expérience prévue

1. Créer un compte Ti Kloud et vérifier l'adresse e-mail.
2. Créer ou rejoindre une organisation.
3. Inviter des membres et attribuer des rôles d'organisation/projet.
4. Créer des projets et consulter la vue d'ensemble, les quotas et la
   consommation.
5. Déployer et gérer des ressources PaaS managées (applications/conteneurs et
   bases de données managées selon le catalogue de lancement à finaliser).
6. Suivre les opérations asynchrones, les erreurs et l'activité d'audit.
7. Ajouter la facturation, les offres et les factures dans une phase ultérieure.

La langue cliente par défaut est le français, avec bascule possible vers
l'anglais. Toutes les chaînes d'interface, e-mails et documents produit sont
conçus pour les deux langues.

## Architecture de haut niveau

```text
Navigateur — console.tikloud.org (FR / EN)
   │  session de compte Ti Kloud (cookie opaque)
   ▼
Application web Console
   ├── pages et composants Topcoat (rendus serveur, réactifs)
   ├── points d'entrée Axum /api/v1 BFF et health checks
   ├── services métier Console + persistance Toasty (PostgreSQL)
   └── client de l'API plan de contrôle / plateforme
          │
          ▼
Plan de contrôle / API de plateforme Ti Kloud (frontière de service ; dépôt et déploiement à décider)
   ├── autorité organisations/projets, quotas, opérations, audit, consommation
   ├── orchestrateur de provisioning PaaS
   ├── identifiants de service OpenStack chiffrés (jamais envoyés aux navigateurs)
   └── clients Rust OpenStack → infrastructure OpenStack
```

La Console n'authentifie jamais les clients avec Keystone et n'envoie jamais de
jetons OpenStack au navigateur. OpenStack est une couche d'exécution interne.

Voir [`docs/architecture.md`](docs/architecture.md).

## Documentation

| Document | Contenu |
|---|---|
| [`docs/product-scope.md`](docs/product-scope.md) · [Français](docs/product-scope.fr.md) | Utilisateurs, parcours, périmètre MVP, frontière facturation ultérieure et hors périmètre |
| [`docs/architecture.md`](docs/architecture.md) | Console, plan de contrôle, OpenStack, identité et frontières d'exécution |
| [`docs/authentication-security.md`](docs/authentication-security.md) | Comptes Ti Kloud, sessions, CSRF, rôles d'organisation, chiffrement, audit et menaces |
| [`docs/data-model.md`](docs/data-model.md) | Entités Toasty : comptes, organisations, projets, ressources, opérations, consommation, facturation ultérieure |
| [`docs/synchronization.md`](docs/synchronization.md) | Orchestration du provisioning, opérations, polling, quotas/consommation, reprises et erreurs |
| [`docs/web-interface.md`](docs/web-interface.md) | Carte des pages, onboarding, navigation organisation/projet, ressources, UX bilingue et accessibilité |
| [`docs/http-api.md`](docs/http-api.md) | Conventions de l'API BFF Console, distincte de la future API publique Ti Kloud |
| [`docs/development.md`](docs/development.md) | Workspace prévu, spike de compatibilité, i18n et tests |
| [`docs/deployment.md`](docs/deployment.md) | Déploiement sur `console.tikloud.org`, connexion au plan de contrôle, base, clés et observabilité |
| [`docs/decisions/0001-console-architecture.md`](docs/decisions/0001-console-architecture.md) | ADR de l'architecture de la Console Ti Kloud |
| [`SECURITY.md`](SECURITY.md) | Signalement des vulnérabilités |

## Dépôts liés

- [Documentation globale Ti Kloud](https://github.com/tikloud/tikloud#documentation)
- [Conception du site vitrine Ti Kloud](https://github.com/tikloud/landing-page#readme)
- [Fondation Rust de clients OpenStack](https://github.com/tikloud/openstack-rust#readme)

## Pas encore dans ce dépôt

- Code Rust, `Cargo.toml`, migrations, assets générés
- Implémentation du plan de contrôle
- Intégrations de facturation/paiement
- CI, Dependabot, configuration de déploiement ou DNS

## Licence

Apache-2.0. OpenStack est une marque déposée de l'OpenInfra Foundation. Ti Kloud
est un projet indépendant et n'est pas un projet OpenStack officiel.
