# Migration Guide

Choose your current version to upgrade directly to the
**bevy_fluent_typed 0.6.0** checkout. The Bevy facade uses
**fluent_typed_codegen 0.3.0**. Standard applications need no direct
generator dependency or intermediate runtime installation.

| Your current version | Start here |
| --- | --- |
| 0.5.0 | [Bevy 0.18 registration, locale confirmation and typed failures](migration-0.5.0.md) |
| 0.4.0 | [fluent-typed 0.10, structured accessors and owned loading](migration-0.4.0.md) |
| 0.3.1 | [Explicit target bindings, Msg and cache policies](migration-0.3.1.md) |
| 0.3.0 | [Native catalog registration and startup](migration-0.3.0.md) |
| 0.2.2 | [Automatic loading, language switching and backend selection](migration-0.2.2.md) |
| 0.2.1 | [Catalog paths, selective embedding and typed errors](migration-0.2.1.md) |
| 0.2.0 | [Native resource waiting](migration-0.2.0.md) |
| 0.1.3 | [Facade, sources, readiness and handwritten providers](migration-0.1.3.md) |

For any older version, include the [0.6.0 behavior and API changes](migration-0.5.0.md).
For versions older than 0.3.1, also apply the
[explicit binding changes](migration-0.3.1.md). The older-version guides link to the
loading, startup and build-configuration steps relevant to those applications.
Versions through 0.4.0 also need the [fluent-typed 0.10 changes](migration-0.4.0.md).

After upgrading, check startup, a language switch, changed message arguments
and target removal/reinsertion in your application. Check visible text and
accessibility labels independently when using both.

[Quickstart](../../README.md#setup) · [Loading guide](../../GUIDE.md) ·
[Changelog](../../CHANGELOG.md)
