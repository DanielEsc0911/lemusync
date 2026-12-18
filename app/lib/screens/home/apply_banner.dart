import 'package:flutter/material.dart';

import '../../app/app_scope.dart';
import '../../app/folders.dart';
import '../../bridge/host/error.dart';
import '../../design/components/ls_banner.dart';
import '../../design/status.dart';
import '../../design/tokens/colors.g.dart';
import '../../design/tokens/size.g.dart';
import '../../design/tokens/space.g.dart';
import '../../design/tokens/type.g.dart';
import '../../l10n/generated/app_localizations.dart';

/// Saves waiting to be written into the emulator's folder, and the Apply
/// action (Android only). Draws nothing when there is nothing pending and no
/// result to show.
class ApplyBanner extends StatefulWidget {
  const ApplyBanner({super.key});

  @override
  State<ApplyBanner> createState() => _ApplyBannerState();
}

class _ApplyBannerState extends State<ApplyBanner> {
  ApplyOutcome? _outcome;
  FoldersController? _watched;
  int _lastPending = 0;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final f = AppScope.foldersOf(context);
    if (f == _watched) return;
    _watched?.removeListener(_onFolders);
    _watched = f?..addListener(_onFolders);
    _lastPending = f?.pending ?? 0;
  }

  @override
  void dispose() {
    _watched?.removeListener(_onFolders);
    super.dispose();
  }

  /// New saves arriving make the shown result stale.
  void _onFolders() {
    final n = _watched?.pending ?? 0;
    final rose = n > _lastPending;
    _lastPending = n;
    if (rose && _outcome != null && mounted) setState(() => _outcome = null);
  }

  Future<void> _apply(FoldersController folders) async {
    final ok = await showDialog<bool>(
      context: context,
      builder: (_) => const _ConfirmDialog(),
    );
    if (ok != true || !mounted) return;
    final outcome = await folders.apply();
    if (!mounted) return;
    final busy = outcome is ApplyFailed && outcome.busy;
    if (busy && _outcome != null) return;
    setState(() => _outcome = outcome);
  }

  @override
  Widget build(BuildContext context) {
    final folders = AppScope.foldersOf(context);
    if (folders == null || !folders.enabled) return const SizedBox.shrink();
    final l = AppLocalizations.of(context);
    final c = Theme.of(context).extension<LsColors>()!;
    return ListenableBuilder(
      listenable: folders,
      builder: (context, _) {
        final lines = _lines(l, _outcome);
        final error = folders.lastError;
        return Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            if (folders.pending > 0) ...[
              const SizedBox(height: LsSpace.md),
              LsBanner(
                tone: LsStatus.attention,
                message: l.foldersPendingBanner(
                  folders.pending,
                  androidEmulatorName,
                ),
                actionLabel: l.foldersApply,
                onAction: folders.applying ? null : () => _apply(folders),
              ),
            ],
            if (folders.applying)
              Padding(
                padding: const EdgeInsets.only(top: LsSpace.sm),
                child: Align(
                  alignment: Alignment.centerLeft,
                  child: SizedBox.square(
                    dimension: LsSize.iconMd,
                    child: CircularProgressIndicator(
                      strokeWidth: LsSize.focusRing,
                      color: c.onSurfaceMuted,
                    ),
                  ),
                ),
              ),
            if (error != null)
              Padding(
                padding: const EdgeInsets.only(top: LsSpace.sm),
                child: Text(
                  hostErrorText(l, error),
                  style: LsType.body.copyWith(color: c.onSurfaceMuted),
                ),
              ),
            if (lines.isNotEmpty) ...[
              for (final line in lines)
                Padding(
                  padding: const EdgeInsets.only(top: LsSpace.sm),
                  child: Text(
                    line,
                    style: LsType.body.copyWith(color: c.onSurfaceMuted),
                  ),
                ),
              Align(
                alignment: Alignment.centerLeft,
                child: TextButton(
                  onPressed: () => setState(() => _outcome = null),
                  child: Text(l.foldersDismiss),
                ),
              ),
            ],
          ],
        );
      },
    );
  }
}

/// The result text of an Apply: one line per fact that is not zero.
List<String> _lines(AppLocalizations l, ApplyOutcome? outcome) =>
    switch (outcome) {
      null => const [],
      ApplyFailed(:final error, :final busy) => [hostErrorText(l, error, busy)],
      ApplyDone(:final report) => [
        l.foldersApplied(report.applied),
        if (report.skipped > 0) l.foldersSkipped(report.skipped),
        if (report.keptEmulator > 0)
          l.foldersKeptEmulator(report.keptEmulator, androidEmulatorName),
        if (report.failedTrees > 0) l.foldersFailedTrees(report.failedTrees),
      ],
    };

/// A host error as text. Errors are values, never thrown to a widget.
String hostErrorText(AppLocalizations l, HostError error, [bool busy = false]) {
  if (busy) return l.hostErrorBusy;
  return switch (error) {
    HostError.engineLocked => l.hostErrorEngineLocked,
    HostError.bindFailed => l.hostErrorBindFailed,
    HostError.config => l.hostErrorConfig,
    HostError.secrets => l.hostErrorSecrets,
    HostError.tree => l.hostErrorTree,
  };
}

class _ConfirmDialog extends StatelessWidget {
  const _ConfirmDialog();

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    return AlertDialog(
      title: Text(l.foldersApplyConfirmTitle),
      content: Text(l.foldersApplyConfirmBody(androidEmulatorName)),
      actions: [
        TextButton(
          autofocus: true,
          onPressed: () => Navigator.of(context).pop(false),
          child: Text(l.foldersApplyCancel),
        ),
        FilledButton(
          onPressed: () => Navigator.of(context).pop(true),
          child: Text(l.foldersApply),
        ),
      ],
    );
  }
}
