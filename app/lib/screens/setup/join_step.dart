import 'package:flutter/material.dart';

import '../../design/components/secret_field.dart';
import '../../design/components/wizard_step.dart';
import '../../design/tokens/space.g.dart';
import '../../l10n/generated/app_localizations.dart';
import '../call_error.dart';
import 'setup_controller.dart';
import 'setup_widgets.dart';

/// Unlock an existing repository using either of its supported secrets.
class JoinStep extends StatefulWidget {
  const JoinStep({super.key, required this.setup});

  final SetupController setup;

  @override
  State<JoinStep> createState() => _JoinStepState();
}

class _JoinStepState extends State<JoinStep> {
  final _secret = TextEditingController();
  bool _recovery = false;

  @override
  void dispose() {
    _secret.dispose();
    super.dispose();
  }

  Future<void> _join() async {
    final secret = _recovery ? _secret.text.trim() : _secret.text;
    _secret.clear();
    await widget.setup.joinRepo(secret, recovery: _recovery);
  }

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final s = widget.setup;
    return WizardStep(
      step: s.stepNumber,
      of: s.stepCount,
      title: l.setupJoin,
      body: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        spacing: LsSpace.md,
        children: [
          StepText(l.setupJoinBody),
          SecretField(
            label: _recovery ? l.setupJoinRecoveryKey : l.setupPassphrase,
            controller: _secret,
            onChanged: (_) => setState(() {}),
          ),
          TextButton(
            onPressed: s.busy
                ? null
                : () => setState(() {
                    _secret.clear();
                    _recovery = !_recovery;
                  }),
            child: Text(
              _recovery ? l.setupJoinUsePassphrase : l.setupJoinUseRecovery,
            ),
          ),
          if (s.busy) StepText(l.setupChecking),
          if (s.error case final error?)
            SetupError(
              state: error,
              cli: s.needsApply ? null : 'lemusync join',
            ),
        ],
      ),
      primary: WizardAction(
        label: l.setupJoinAction,
        onPressed: !s.busy && _secret.text.trim().isNotEmpty ? _join : null,
      ),
      secondary: s.canGoBack
          ? WizardAction(label: l.setupBack, onPressed: s.goBack)
          : null,
    );
  }
}
