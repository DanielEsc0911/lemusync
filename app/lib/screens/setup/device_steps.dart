import 'package:flutter/material.dart';

import '../../app/app_scope.dart';
import '../../app/folders.dart';
import '../../bridge/link/setup_model.dart';
import '../../design/components/status_hero.dart';
import '../../design/components/wizard_step.dart';
import '../../design/status.dart';
import '../../design/tokens/colors.g.dart';
import '../../design/tokens/space.g.dart';
import '../../design/tokens/type.g.dart';
import '../../l10n/generated/app_localizations.dart';
import '../call_error.dart';
import '../home/apply_banner.dart';
import 'setup_controller.dart';
import 'setup_widgets.dart';

WizardAction? _back(AppLocalizations l, SetupController s) =>
    s.canGoBack ? WizardAction(label: l.setupBack, onPressed: s.goBack) : null;

/// Welcome: what LemuSync does, then Create.
class WelcomeStep extends StatelessWidget {
  const WelcomeStep({super.key, required this.setup, required this.of});

  final SetupController setup;
  final int of;

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    return WizardStep(
      step: 1,
      of: of,
      title: l.setupWelcomeTitle,
      body: StepText(l.setupWelcomeBody),
      primary: WizardAction(label: l.setupCreate, onPressed: setup.beginCreate),
      secondary: WizardAction(label: l.setupJoin, onPressed: setup.beginJoin),
    );
  }
}

/// You: the player's name.
class PlayerStep extends StatefulWidget {
  const PlayerStep({super.key, required this.setup, required this.of});

  final SetupController setup;
  final int of;

  @override
  State<PlayerStep> createState() => _PlayerStepState();
}

class _PlayerStepState extends State<PlayerStep> {
  late final _name = TextEditingController(text: widget.setup.playerName);

  @override
  void dispose() {
    _name.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final s = widget.setup;
    final error = s.error;
    return WizardStep(
      step: s.stepNumber,
      of: widget.of,
      title: l.setupYouTitle,
      body: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        spacing: LsSpace.md,
        children: [
          StepText(l.setupYouBody),
          TextField(
            controller: _name,
            decoration: InputDecoration(labelText: l.setupPlayerName),
            textInputAction: TextInputAction.done,
            onChanged: (v) {
              s.edit(playerName: v);
              setState(() {});
            },
            onSubmitted: (_) => s.addPlayer(),
          ),
          if (error != null)
            SetupError(
              state: error,
              cli: s.needsApply ? null : 'lemusync players add',
            ),
        ],
      ),
      secondary: _back(l, s),
      primary: WizardAction(
        label: l.setupNext,
        onPressed: _name.text.trim().isNotEmpty && !s.busy ? s.addPlayer : null,
      ),
    );
  }
}

/// This device: its name, read-only.
class DeviceStep extends StatelessWidget {
  const DeviceStep({super.key, required this.setup, required this.of});

  final SetupController setup;
  final int of;

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final c = Theme.of(context).extension<LsColors>()!;
    return WizardStep(
      step: setup.stepNumber,
      of: of,
      title: l.setupDeviceTitle,
      body: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        spacing: LsSpace.md,
        children: [
          StepText(l.setupDeviceBody),
          Text(
            setup.device ?? '',
            style: LsType.title.copyWith(color: c.onSurface),
          ),
        ],
      ),
      secondary: _back(l, setup),
      primary: WizardAction(label: l.setupNext, onPressed: setup.next),
    );
  }
}

/// Find emulators: scan, one tap per suggested folder, and the folder picker
/// for an emulator the scan could not find (Android: "Choose Dolphin's
/// folder"; desktop: "Add a folder").
class EmulatorsStep extends StatefulWidget {
  const EmulatorsStep({super.key, required this.setup, required this.of});

  final SetupController setup;
  final int of;

  @override
  State<EmulatorsStep> createState() => _EmulatorsStepState();
}

class _EmulatorsStepState extends State<EmulatorsStep> {
  @override
  void initState() {
    super.initState();
    if (!widget.setup.scanned) {
      WidgetsBinding.instance.addPostFrameCallback((_) => widget.setup.scan());
    }
  }

  List<Widget> _actions(AppLocalizations l, SetupController s) {
    final busy = s.busy;
    final out = <Widget>[];
    for (final InstallDto i in s.installs) {
      out.add(
        Text(
          i.emulator,
          style: LsType.label.copyWith(
            color: Theme.of(context).extension<LsColors>()!.onSurface,
          ),
        ),
      );
      if (s.needsApply) {
        if (!i.granted) {
          out.add(
            OutlinedButton(
              onPressed: busy ? null : () => s.chooseFolder(i.emulator),
              child: Text(l.setupChooseEmulatorFolder(i.emulator)),
            ),
          );
        }
      } else {
        for (final path in i.needsGrant) {
          out.add(
            OutlinedButton(
              onPressed: busy ? null : () => s.grant(path),
              child: Text(l.setupGrantFolder(path)),
            ),
          );
        }
      }
    }
    if (s.needsApply) {
      final has = s.installs.any((i) => i.emulator == androidEmulatorId);
      if (!has) {
        out.add(
          OutlinedButton(
            onPressed: busy ? null : () => s.chooseFolder(androidEmulatorId),
            child: Text(l.setupChooseEmulatorFolder(androidEmulatorName)),
          ),
        );
      }
    } else {
      out.add(
        OutlinedButton(
          onPressed: busy ? null : () => s.chooseFolder(''),
          child: Text(l.setupAddFolder),
        ),
      );
    }
    return out;
  }

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final s = widget.setup;
    final error = s.error;
    return WizardStep(
      step: s.stepNumber,
      of: widget.of,
      title: l.setupEmulatorsTitle,
      body: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        spacing: LsSpace.md,
        children: [
          StepText(l.setupEmulatorsBody),
          if (s.busy) StepText(l.setupScanning),
          if (!s.busy && s.scanned && s.installs.isEmpty)
            StepText(l.setupNoEmulators),
          ..._actions(l, s),
          if (error != null)
            SetupError(
              state: error,
              cli: s.needsApply ? null : 'lemusync scan',
            ),
        ],
      ),
      secondary: s.canLeaveAtStart
          ? WizardAction(
              label: l.setupBack,
              onPressed: () => Navigator.of(context).maybePop(),
            )
          : _back(l, s),
      primary: WizardAction(
        label: l.setupNext,
        onPressed: s.busy ? null : s.next,
      ),
    );
  }
}

/// Games found: the saves the scan found, read-only.
class GamesStep extends StatelessWidget {
  const GamesStep({super.key, required this.setup, required this.of});

  final SetupController setup;
  final int of;

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final c = Theme.of(context).extension<LsColors>()!;
    final found = setup.found;
    return WizardStep(
      step: setup.stepNumber,
      of: of,
      title: l.setupGamesTitle,
      body: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        spacing: LsSpace.sm,
        children: [
          StepText(found.isEmpty ? l.setupGamesEmpty : l.setupGamesBody),
          for (final f in found)
            Text(
              l.setupGameRow(f.save.game, f.save.files),
              style: LsType.body.copyWith(color: c.onSurface),
            ),
        ],
      ),
      secondary: _back(l, setup),
      primary: WizardAction(label: l.setupNext, onPressed: setup.next),
    );
  }
}

/// Initial sync: the confirmation, then live progress from the status stream.
/// On Android the pulled saves wait for Apply, so the Home banner's own
/// confirmation shows here too.
class SyncStep extends StatelessWidget {
  const SyncStep({
    super.key,
    required this.setup,
    required this.of,
    required this.onFinish,
  });

  final SetupController setup;
  final int of;
  final VoidCallback onFinish;

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final s = setup;
    final state = AppScope.of(context).state;
    final lsStatus = state.lsStatus ?? LsStatus.scanning;
    final error = s.error;
    final started = s.syncStarted;
    return WizardStep(
      step: setup.stepNumber,
      of: of,
      title: l.setupSyncTitle,
      body: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: LsSpace.md,
        children: [
          StepText(l.setupSyncBody),
          if (s.busy || started) ...[
            StatusHero(
              status: lsStatus,
              uploads: state.status?.uploads ?? 0,
              downloads: state.status?.downloads ?? 0,
            ),
            StepText(s.busy ? l.setupSyncRunning : l.setupSyncDone),
            if (started && s.needsApply) const ApplyBanner(),
          ],
          if (s.busy) StepText(l.setupChecking),
          if (error != null)
            SetupError(
              state: error,
              cli: s.needsApply ? null : 'lemusync sync',
            ),
        ],
      ),
      secondary: started ? null : _back(l, s),
      primary: started
          ? WizardAction(label: l.setupFinish, onPressed: onFinish)
          : WizardAction(
              label: l.setupSyncStart,
              onPressed: s.busy ? null : s.startFirstSync,
            ),
    );
  }
}
