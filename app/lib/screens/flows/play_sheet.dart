import 'package:flutter/material.dart';

import '../../app/app_scope.dart';
import '../../app/format.dart';
import '../../app/play_session.dart';
import '../../bridge/link/flow_model.dart';
import '../../bridge/link/model.dart' as dto;
import '../../design/components/confirm_dialog.dart';
import '../../design/components/conflict_compare.dart';
import '../../design/components/lease_badge.dart';
import '../../design/components/ls_banner.dart';
import '../../design/components/progress_ring.dart';
import '../../design/status.dart';
import '../../design/tokens/colors.g.dart';
import '../../design/tokens/size.g.dart';
import '../../design/tokens/space.g.dart';
import '../../design/tokens/type.g.dart';
import '../../l10n/generated/app_localizations.dart';
import '../call_error.dart';
import '../home/home_screen.dart' show Clock;
import '../home/status_mapper.dart';

/// Whether Play is offered for [game] here: it can be launched, the platform
/// can launch (not Android, D64) and there is a player to play as.
bool canPlay(BuildContext context, dto.GameEntry game) =>
    game.launchable &&
    AppScope.pickerOf(context)?.needsApply != true &&
    AppScope.of(context).state.players.isNotEmpty;

/// "Play" with one player, "Play as…" with several (no implicit default).
String playLabel(BuildContext context) {
  final l = AppLocalizations.of(context);
  return AppScope.of(context).state.players.length > 1 ? l.playAs : l.gamePlay;
}

/// Plays [game]: the only player plays at once, with several the user picks
/// first, unless [player] is given (a stream's own Play). Starts the session (or reopens the running one for the same game)
/// and shows the sheet. Another game's running session is refused with a
/// message. The session outlives the sheet.
Future<void> playGame(
  BuildContext context,
  dto.GameEntry game, {
  String? player,
  Clock clock = DateTime.now,
}) async {
  final app = AppScope.of(context);
  final l = AppLocalizations.of(context);
  final messenger = ScaffoldMessenger.maybeOf(context);
  final running = app.activePlay;
  if (running != null && !running.isFor(game.emulator, game.key)) {
    messenger?.showSnackBar(SnackBar(content: Text(l.playBusyOther)));
    return;
  }
  final players = app.state.players;
  if (players.isEmpty) return;
  player = running?.player ?? player;
  if (player == null) {
    player = players.length == 1 ? players.first : await _pickPlayer(context);
    if (player == null || !context.mounted) return;
  }
  final ctl = app.startPlay(
    player: player,
    emulator: game.emulator,
    game: game.key,
    name: game.name,
  );
  if (ctl == null) {
    messenger?.showSnackBar(SnackBar(content: Text(l.playBusyOther)));
    return;
  }
  await showPlaySheet(context, ctl, clock: clock);
}

Future<String?> _pickPlayer(BuildContext context) {
  final l = AppLocalizations.of(context);
  final players = AppScope.of(context).state.players;
  return showDialog<String>(
    context: context,
    builder: (ctx) => SimpleDialog(
      title: Text(l.playPickTitle),
      children: [
        for (final p in players)
          SimpleDialogOption(
            onPressed: () => Navigator.of(ctx).pop(p),
            child: Text(p),
          ),
      ],
    ),
  );
}

/// Shows [ctl] in a bottom sheet. Closing it on a question sends `Refuse`;
/// closing it in any other state leaves the session running.
Future<void> showPlaySheet(
  BuildContext context,
  PlayController ctl, {
  Clock clock = DateTime.now,
}) async {
  final app = AppScope.of(context);
  ctl.sheetOpen = true;
  await showModalBottomSheet<void>(
    context: context,
    isScrollControlled: true,
    useSafeArea: true,
    constraints: const BoxConstraints(maxWidth: LsSize.breakpointMedium),
    builder: (_) => PlaySheet(controller: ctl, clock: clock),
  );
  ctl.sheetOpen = false;
  ctl.sheetClosed();
  // A result the user saw in the sheet needs no banner.
  if (ctl.finished) app.dismissPlayResult();
}

/// The play flow's one sheet: step, question or result.
class PlaySheet extends StatelessWidget {
  const PlaySheet({super.key, required this.controller, this.clock});

  final PlayController controller;
  final Clock? clock;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: controller,
    builder: (context, _) =>
        _Body(ctl: controller, now: (clock ?? DateTime.now)()),
  );
}

class _Body extends StatelessWidget {
  const _Body({required this.ctl, required this.now});

  final PlayController ctl;
  final DateTime now;

  Future<void> _anyway(BuildContext context) async {
    final l = AppLocalizations.of(context);
    final yes = await ConfirmDialog.show(
      context,
      title: l.playAnywayTitle,
      body: l.playAnywayBody,
      confirmLabel: l.playAnyway,
      destructive: true,
    );
    if (yes) ctl.answer(const PlayAnswerDto.playAnyway());
  }

  Future<void> _takeOver(BuildContext context, String by) async {
    final l = AppLocalizations.of(context);
    final yes = await ConfirmDialog.show(
      context,
      title: l.playTakeOverTitle,
      body: l.playTakeOverBody(by),
      confirmLabel: l.playTakeOver,
      destructive: true,
    );
    if (yes) ctl.answer(const PlayAnswerDto.takeOver());
  }

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final c = Theme.of(context).extension<LsColors>()!;
    final title = gameTitle(ctl.name, ctl.game);
    final q = ctl.question;
    final r = ctl.result;
    final err = ctl.error;
    Widget busy(String text) => Row(
      spacing: LsSpace.sm,
      children: [
        const ProgressRing(),
        Expanded(
          child: Text(text, style: LsType.body.copyWith(color: c.onSurface)),
        ),
      ],
    );
    final children = <Widget>[
      Semantics(
        header: true,
        child: Text(
          l.playSheetTitle(title),
          style: LsType.headline.copyWith(color: c.onSurface),
        ),
      ),
      switch ((q, r, err)) {
        (PlayQuestionDto_Lease(:final by, :final agoS, :final stale), _, _) =>
          _lease(context, l, c, by, agoS, stale),
        (PlayQuestionDto_Conflict(:final conflict), _, _) => _conflict(
          context,
          l,
          c,
          conflict,
        ),
        (_, final PlayResultDto done, _) => Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: LsSpace.md,
          children: [
            LsBanner(
              tone: LsStatus.synced,
              message: done.uploaded.version == null
                  ? l.playDoneUnchanged
                  : l.playDone(
                      l.compareFiles(done.uploaded.files),
                      formatBytes(done.uploaded.bytes),
                    ),
            ),
            FilledButton(
              onPressed: () => Navigator.of(context).maybePop(),
              child: Text(l.flowDone),
            ),
          ],
        ),
        (_, _, final dto.ConnectionState e) => Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: LsSpace.md,
          children: [
            SetupError(
              state: e,
              cli: AppScope.pickerOf(context)?.needsApply == true
                  ? null
                  : 'lemusync play ${ctl.game} --emu ${ctl.emulator} '
                        '--as ${ctl.player}',
            ),
            OutlinedButton(
              onPressed: () => Navigator.of(context).maybePop(),
              child: Text(l.detailClose),
            ),
          ],
        ),
        _ => Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: LsSpace.md,
          children: [
            busy(switch (ctl.step) {
              null || PlayStepDto.pulling => l.playPulling,
              PlayStepDto.waitingForLease => l.playWaiting,
              PlayStepDto.playing => l.playPlaying,
              PlayStepDto.uploading => l.playUploading,
            }),
            if (ctl.step == PlayStepDto.playing)
              OutlinedButton(
                onPressed: () => Navigator.of(context).maybePop(),
                child: Text(l.detailClose),
              ),
          ],
        ),
      },
    ];
    return SafeArea(
      child: SingleChildScrollView(
        padding: const EdgeInsets.all(LsSpace.lg),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          spacing: LsSpace.md,
          children: children,
        ),
      ),
    );
  }

  Widget _lease(
    BuildContext context,
    AppLocalizations l,
    LsColors c,
    String by,
    BigInt agoS,
    bool stale,
  ) {
    final age = relative(
      l,
      now,
      now.millisecondsSinceEpoch - agoS.toInt() * 1000,
    );
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      spacing: LsSpace.md,
      children: [
        Semantics(
          header: true,
          child: Text(
            l.playLeaseTitle,
            style: LsType.title.copyWith(color: c.onSurface),
          ),
        ),
        LeaseBadge(device: by, age: age, stale: stale),
        Text(
          stale ? l.playLeaseStaleHint : l.playLeaseHeld,
          style: LsType.body.copyWith(color: c.onSurfaceMuted),
        ),
        Wrap(
          spacing: LsSpace.sm,
          runSpacing: LsSpace.sm,
          children: [
            FilledButton(
              onPressed: () => ctl.answer(const PlayAnswerDto.wait()),
              child: Text(l.playWait),
            ),
            OutlinedButton(
              onPressed: () => _anyway(context),
              child: Text(l.playAnyway),
            ),
            if (stale)
              OutlinedButton(
                onPressed: () => _takeOver(context, by),
                child: Text(l.playTakeOver),
              ),
          ],
        ),
      ],
    );
  }

  Widget _conflict(
    BuildContext context,
    AppLocalizations l,
    LsColors c,
    ConflictDto k,
  ) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      spacing: LsSpace.md,
      children: [
        Semantics(
          header: true,
          child: Text(
            l.playConflictTitle,
            style: LsType.title.copyWith(color: c.onSurface),
          ),
        ),
        Text(
          l.playConflictBody,
          style: LsType.body.copyWith(color: c.onSurfaceMuted),
        ),
        ConflictCompare(
          heads: [
            for (final h in k.heads)
              CompareHead(
                id: h.version,
                device: h.device,
                when: relative(l, now, h.createdMs.toInt()),
                size: formatBytes(h.bytes),
                files: h.files,
              ),
          ],
          onChoose: (h) => ctl.answer(PlayAnswerDto.keep(version: h.id)),
          footer: OutlinedButton(
            onPressed: () => ctl.answer(const PlayAnswerDto.keep()),
            child: Text(l.playLocalCopy),
          ),
        ),
      ],
    );
  }
}
