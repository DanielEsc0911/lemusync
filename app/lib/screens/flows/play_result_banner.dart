import 'package:flutter/material.dart';

import '../../app/app_scope.dart';
import '../../app/format.dart';
import '../../bridge/link/model.dart' as dto;
import '../../design/components/ls_banner.dart';
import '../../design/status.dart';
import '../../design/tokens/colors.g.dart';
import '../../design/tokens/space.g.dart';
import '../../design/tokens/type.g.dart';
import '../../l10n/generated/app_localizations.dart';
import '../call_error.dart';
import '../home/status_mapper.dart';

/// The result of the last play session, kept until dismissed so it is never
/// lost when the sheet was closed while the emulator ran. Nothing when no
/// finished session waits.
class PlayResultBanner extends StatelessWidget {
  const PlayResultBanner({super.key});

  @override
  Widget build(BuildContext context) {
    final app = AppScope.of(context);
    final p = app.finishedPlay;
    if (p == null) return const SizedBox.shrink();
    final l = AppLocalizations.of(context);
    final c = Theme.of(context).extension<LsColors>()!;
    final title = gameTitle(p.name, p.game);
    final r = p.result;
    final e = p.error;
    final muted = LsType.caption.copyWith(color: c.onSurfaceMuted);
    return Padding(
      padding: const EdgeInsets.only(bottom: LsSpace.md),
      child: LsBanner(
        tone: e != null || r == null ? LsStatus.error : LsStatus.synced,
        message: r != null
            ? (r.uploaded.version == null
                  ? l.playDoneUnchanged
                  : l.playDone(
                      l.compareFiles(r.uploaded.files),
                      formatBytes(r.uploaded.bytes),
                    ))
            : l.playResultFailed(title),
        detail: Text(
          r != null
              ? title
              : setupErrorText(l, e ?? const dto.ConnectionState.notRunning()),
          style: muted,
        ),
        actionLabel: l.playResultDismiss,
        onAction: app.dismissPlayResult,
      ),
    );
  }
}
