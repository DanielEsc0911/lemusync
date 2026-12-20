import 'package:flutter/material.dart';

import '../../design/components/empty_state.dart';
import '../../l10n/generated/app_localizations.dart';

/// Settings > Emulators. A placeholder until its task fills it.
class EmulatorsPage extends StatelessWidget {
  const EmulatorsPage({super.key});

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    return Center(
      child: SingleChildScrollView(
        child: EmptyState(
          title: l.settingsComingTitle,
          body: l.settingsComingBody,
        ),
      ),
    );
  }
}
