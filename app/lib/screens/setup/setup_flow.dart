import 'package:flutter/material.dart';

import '../../app/app_scope.dart';
import '../../app/folder_picker.dart';
import '../../design/tokens/size.g.dart';
import 'device_steps.dart';
import 'join_step.dart';
import 'map_accounts_step.dart';
import 'secret_steps.dart';
import 'setup_controller.dart';
import 'storage_step.dart';

/// First run (create) as one pushed route (navigation spec, First run). It
/// owns a [SetupController] and shows its current step; system Back goes one
/// step back, and does nothing on the recovery key (it cannot be skipped).
class SetupFlow extends StatefulWidget {
  const SetupFlow({super.key, required this.setup});

  final SetupController setup;

  /// Pushes the flow from Home, resuming at the step the daemon's state
  /// allows (V-FLOW-2).
  static Future<void> open(BuildContext context, {bool resumeDolphin = false}) {
    final scope = AppScope.of(context);
    final picker =
        AppScope.pickerOf(context) ??
        PlatformFolderPicker(grantAdd: scope.link.grantAdd);
    final setup = SetupController(
      scope.link,
      picker,
      start: resumeDolphin
          ? SetupStep.emulators
          : SetupController.resumeStep(scope.state),
      joining: resumeDolphin,
    )..useDevice(scope.state.device);
    return Navigator.of(context).push(
      MaterialPageRoute<void>(
        fullscreenDialog: true,
        builder: (_) => SetupFlow(setup: setup),
      ),
    );
  }

  @override
  State<SetupFlow> createState() => _SetupFlowState();
}

class _SetupFlowState extends State<SetupFlow> {
  @override
  void dispose() {
    widget.setup.dispose();
    super.dispose();
  }

  void _finish() {
    AppScope.maybeRead(context)?.refresh();
    Navigator.of(context).pop();
  }

  Widget _step(SetupController s) => switch (s.step) {
    SetupStep.welcome => WelcomeStep(setup: s, of: s.stepCount),
    SetupStep.storage => StorageStep(setup: s, of: s.stepCount),
    SetupStep.passphrase =>
      s.joining
          ? JoinStep(setup: s)
          : PassphraseStep(setup: s, of: s.stepCount),
    SetupStep.recoveryKey => RecoveryKeyStep(setup: s, of: s.stepCount),
    SetupStep.you => PlayerStep(setup: s, of: s.stepCount),
    SetupStep.device => DeviceStep(setup: s, of: s.stepCount),
    SetupStep.emulators => EmulatorsStep(setup: s, of: s.stepCount),
    SetupStep.games => GamesStep(setup: s, of: s.stepCount),
    SetupStep.mapAccounts => MapAccountsStep(setup: s),
    SetupStep.sync => SyncStep(setup: s, of: s.stepCount, onFinish: _finish),
  };

  @override
  Widget build(BuildContext context) {
    final s = widget.setup;
    return ListenableBuilder(
      // The sync step also follows the daemon's status.
      listenable: Listenable.merge([s, AppScope.of(context)]),
      builder: (context, _) => PopScope(
        // The first step and You can be left (setup resumes from Home); the
        // recovery key cannot; the rest go back one step.
        canPop:
            s.step == SetupStep.welcome ||
            s.step == SetupStep.you ||
            s.canLeaveAtStart,
        onPopInvokedWithResult: (didPop, _) {
          if (!didPop) s.goBack();
        },
        child: Scaffold(
          body: SafeArea(
            child: Align(
              alignment: Alignment.topCenter,
              child: ConstrainedBox(
                constraints: const BoxConstraints(
                  maxWidth: LsSize.breakpointMedium,
                ),
                child: KeyedSubtree(key: ValueKey(s.step), child: _step(s)),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
