import 'package:flutter/material.dart';

import '../../app/app_scope.dart';
import '../../bridge/link/model.dart' as dto;
import '../../design/tokens/colors.g.dart';
import '../../design/tokens/space.g.dart';
import '../../design/tokens/type.g.dart';
import '../../l10n/generated/app_localizations.dart';

/// Where the source lives (MPL-2.0).
const repoUrl = 'https://github.com/DanielEsc0911/lemusync';

/// Settings > About: what this is, the daemon's version and the source.
class AboutPage extends StatelessWidget {
  const AboutPage({super.key});

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final c = Theme.of(context).extension<LsColors>()!;
    final connection = AppScope.of(context).state.connection;
    final version = switch (connection) {
      dto.ConnectionState_Online(:final daemonVersion) => daemonVersion,
      _ => l.settingsAboutUnknown,
    };
    Widget row(String label, String value) => MergeSemantics(
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: LsSpace.sm),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(
              label,
              style: LsType.caption.copyWith(color: c.onSurfaceMuted),
            ),
            SelectableText(
              value,
              style: LsType.body.copyWith(color: c.onSurface),
            ),
          ],
        ),
      ),
    );
    return ListView(
      padding: const EdgeInsets.all(LsSpace.lg),
      children: [
        Text(
          l.settingsAboutBody,
          style: LsType.body.copyWith(color: c.onSurfaceMuted),
        ),
        const SizedBox(height: LsSpace.md),
        row(l.settingsAboutDaemon, version),
        row(l.settingsAboutSource, repoUrl),
        row(l.settingsAboutLicense, 'MPL-2.0'),
      ],
    );
  }
}
