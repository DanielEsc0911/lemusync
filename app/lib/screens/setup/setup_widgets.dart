import 'package:flutter/material.dart';

import '../../bridge/link/model.dart' as dto;
import '../../design/status.dart';
import '../../design/tokens/colors.g.dart';
import '../../design/tokens/size.g.dart';
import '../../design/tokens/space.g.dart';
import '../../design/tokens/type.g.dart';
import '../../l10n/generated/app_localizations.dart';
import '../command_line.dart';

/// The localized text for a failed setup call, chosen by the daemon's error
/// code (config-and-cli, Error codes). The raw message is never shown.
String setupErrorText(AppLocalizations l, dto.ConnectionState state) =>
    switch (state) {
      dto.ConnectionState_Failed(
        code: 'usage',
        message: 'save_location_unknown',
      ) =>
        l.setupErrorDolphinCardMissing,
      dto.ConnectionState_Failed(:final code) => switch (code) {
        'backend_offline' => l.setupErrorOffline,
        'backend_auth' => l.setupErrorAuth,
        'backend_quota' => l.setupErrorQuota,
        'backend' => l.setupErrorBackend,
        'sync_timeout' => l.setupSyncTimeout,
        'engine_locked' => l.hostErrorEngineLocked,
        'bind_failed' => l.hostErrorBindFailed,
        'config' => l.hostErrorConfig,
        'secrets' => l.hostErrorSecrets,
        'tree' => l.hostErrorTree,
        'busy' => l.hostErrorBusy,
        _ => l.setupErrorOther(code),
      },
      _ => l.setupErrorService,
    };

/// A failed call: its localized text and, where there is a terminal (desktop),
/// the CLI line that does the same (P5). [cli] is null on Android.
class SetupError extends StatelessWidget {
  const SetupError({super.key, required this.state, this.cli});

  final dto.ConnectionState state;
  final String? cli;

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final c = Theme.of(context).extension<LsColors>()!;
    return Semantics(
      liveRegion: true,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        spacing: LsSpace.sm,
        children: [
          Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            spacing: LsSpace.sm,
            children: [
              Icon(
                LsStatus.error.icon,
                size: LsSize.iconSm,
                color: LsStatus.error.color(c),
              ),
              Expanded(
                child: Text(
                  setupErrorText(l, state),
                  style: LsType.body.copyWith(color: c.onSurface),
                ),
              ),
            ],
          ),
          if (cli != null) ...[
            Text(
              l.setupCliLead,
              style: LsType.caption.copyWith(color: c.onSurfaceMuted),
            ),
            CommandLine(command: cli!),
          ],
        ],
      ),
    );
  }
}

/// Body text of a step.
class StepText extends StatelessWidget {
  const StepText(this.text, {super.key});

  final String text;

  @override
  Widget build(BuildContext context) {
    final c = Theme.of(context).extension<LsColors>()!;
    return Text(text, style: LsType.body.copyWith(color: c.onSurfaceMuted));
  }
}
