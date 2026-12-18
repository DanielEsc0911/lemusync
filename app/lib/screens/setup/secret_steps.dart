import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../design/components/ls_surface.dart';
import '../../design/components/secret_field.dart';
import '../../design/components/wizard_step.dart';
import '../../design/tokens/colors.g.dart';
import '../../design/tokens/space.g.dart';
import '../../design/tokens/type.g.dart';
import '../../l10n/generated/app_localizations.dart';
import '../call_error.dart';
import 'setup_controller.dart';
import 'setup_widgets.dart';

/// Passphrase, typed twice. Both fields are cleared once `init` has answered.
class PassphraseStep extends StatefulWidget {
  const PassphraseStep({super.key, required this.setup, required this.of});

  final SetupController setup;
  final int of;

  @override
  State<PassphraseStep> createState() => _PassphraseStepState();
}

class _PassphraseStepState extends State<PassphraseStep> {
  final _first = TextEditingController();
  final _again = TextEditingController();

  @override
  void dispose() {
    _first.clear();
    _again.clear();
    _first.dispose();
    _again.dispose();
    super.dispose();
  }

  bool get _short =>
      _first.text.isNotEmpty && _first.text.length < SecretField.shortBelow;
  bool get _mismatch => _again.text.isNotEmpty && _again.text != _first.text;
  bool get _valid =>
      _first.text.length >= SecretField.shortBelow &&
      _again.text == _first.text;

  Future<void> _create() async {
    final pass = _first.text;
    await widget.setup.createRepo(pass);
    // The passphrase never outlives its call.
    _first.clear();
    _again.clear();
    if (mounted) setState(() {});
  }

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final s = widget.setup;
    final error = s.error;
    return WizardStep(
      step: widget.setup.stepNumber,
      of: widget.of,
      title: l.setupPassphraseTitle,
      body: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        spacing: LsSpace.md,
        children: [
          StepText(l.setupPassphraseBody),
          SecretField(
            label: l.setupPassphrase,
            controller: _first,
            newSecret: true,
            errorText: _short ? l.setupPassphraseShort : null,
            textInputAction: TextInputAction.next,
            onChanged: (_) => setState(() {}),
          ),
          SecretField(
            label: l.setupPassphraseAgain,
            controller: _again,
            errorText: _mismatch ? l.setupPassphraseMismatch : null,
            onChanged: (_) => setState(() {}),
          ),
          if (s.busy) StepText(l.setupChecking),
          if (error != null)
            SetupError(
              state: error,
              cli: s.needsApply ? null : 'lemusync init',
            ),
        ],
      ),
      secondary: s.canGoBack
          ? WizardAction(label: l.setupBack, onPressed: s.goBack)
          : null,
      primary: WizardAction(
        label: l.setupPassphraseCreate,
        onPressed: _valid && !s.busy ? _create : null,
      ),
    );
  }
}

/// The recovery key, shown once. Next stays disabled until the user says they
/// saved it, and there is no Back: the repo already exists.
class RecoveryKeyStep extends StatefulWidget {
  const RecoveryKeyStep({super.key, required this.setup, required this.of});

  final SetupController setup;
  final int of;

  @override
  State<RecoveryKeyStep> createState() => _RecoveryKeyStepState();
}

class _RecoveryKeyStepState extends State<RecoveryKeyStep> {
  bool _saved = false;
  bool _copied = false;

  Future<void> _copy(String key) async {
    await Clipboard.setData(ClipboardData(text: key));
    if (mounted) setState(() => _copied = true);
  }

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final c = Theme.of(context).extension<LsColors>()!;
    final key = widget.setup.recoveryKey ?? '';
    return WizardStep(
      step: widget.setup.stepNumber,
      of: widget.of,
      title: l.setupRecoveryTitle,
      body: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        spacing: LsSpace.md,
        children: [
          StepText(l.setupRecoveryBody),
          LsSurface(
            level: LsSurfaceLevel.sunken,
            padding: const EdgeInsets.all(LsSpace.md),
            child: SizedBox(
              width: double.infinity,
              child: SelectableText(
                key,
                style: LsType.mono.copyWith(color: c.onSurface),
              ),
            ),
          ),
          Align(
            alignment: AlignmentDirectional.centerStart,
            child: OutlinedButton(
              onPressed: () => _copy(key),
              child: Text(
                _copied ? l.setupRecoveryCopied : l.setupRecoveryCopy,
              ),
            ),
          ),
          CheckboxListTile(
            contentPadding: EdgeInsets.zero,
            controlAffinity: ListTileControlAffinity.leading,
            value: _saved,
            title: Text(l.setupRecoverySaved),
            onChanged: (v) => setState(() => _saved = v ?? false),
          ),
        ],
      ),
      primary: WizardAction(
        label: l.setupNext,
        onPressed: _saved ? widget.setup.acknowledgeRecoveryKey : null,
      ),
    );
  }
}
