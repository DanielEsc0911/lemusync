import 'package:flutter/material.dart';

import '../../design/components/secret_field.dart';
import '../../design/components/wizard_step.dart';
import '../../design/tokens/colors.g.dart';
import '../../design/tokens/space.g.dart';
import '../../design/tokens/type.g.dart';
import '../../l10n/generated/app_localizations.dart';
import '../call_error.dart';
import 'setup_controller.dart';
import 'setup_widgets.dart';

/// Storage: S3-compatible fields (and a local folder where the platform has
/// one), then a probe. A failed probe stays here with the error's text.
class StorageStep extends StatefulWidget {
  const StorageStep({super.key, required this.setup, required this.of});

  final SetupController setup;
  final int of;

  @override
  State<StorageStep> createState() => _StorageStepState();
}

class _StorageStepState extends State<StorageStep> {
  SetupController get _s => widget.setup;
  late final _endpoint = TextEditingController(text: _s.endpoint);
  late final _bucket = TextEditingController(text: _s.bucket);
  late final _region = TextEditingController(text: _s.region);
  late final _keyId = TextEditingController(text: _s.accessKeyId);
  final _secret = TextEditingController();

  @override
  void dispose() {
    _secret.clear();
    for (final c in [_endpoint, _bucket, _region, _keyId, _secret]) {
      c.dispose();
    }
    super.dispose();
  }

  bool get _ready => _s.kind == StorageKind.s3
      ? _s.s3Complete && _secret.text.isNotEmpty
      : _s.localPath != null;

  Future<void> _probe() async {
    if (_s.kind == StorageKind.local) return _s.addLocal();
    final secret = _secret.text;
    await _s.addS3(secret);
    // The secret never outlives its call.
    _secret.clear();
  }

  Widget _field(
    TextEditingController c,
    String label,
    void Function(String) onChanged, {
    TextInputType? type,
  }) => TextField(
    controller: c,
    keyboardType: type,
    autocorrect: false,
    enableSuggestions: false,
    decoration: InputDecoration(labelText: label),
    onChanged: (v) {
      onChanged(v);
      setState(() {});
    },
  );

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final c = Theme.of(context).extension<LsColors>()!;
    final s = _s;
    final error = s.error;
    return WizardStep(
      step: widget.setup.stepNumber,
      of: widget.of,
      title: l.setupStorageTitle,
      body: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        spacing: LsSpace.md,
        children: [
          StepText(l.setupStorageBody),
          if (s.supportsLocalFolder)
            SegmentedButton<StorageKind>(
              segments: [
                ButtonSegment(
                  value: StorageKind.s3,
                  label: Text(l.setupStorageS3),
                ),
                ButtonSegment(
                  value: StorageKind.local,
                  label: Text(l.setupStorageLocal),
                ),
              ],
              selected: {s.kind},
              onSelectionChanged: (v) => s.setKind(v.first),
            ),
          if (s.kind == StorageKind.s3) ...[
            _field(
              _endpoint,
              l.setupEndpoint,
              (v) => s.edit(endpoint: v),
              type: TextInputType.url,
            ),
            _field(_bucket, l.setupBucket, (v) => s.edit(bucket: v)),
            _field(_region, l.setupRegion, (v) => s.edit(region: v)),
            _field(_keyId, l.setupAccessKeyId, (v) => s.edit(accessKeyId: v)),
            SecretField(
              label: l.setupSecretKey,
              controller: _secret,
              onChanged: (_) => setState(() {}),
            ),
          ] else ...[
            OutlinedButton(
              onPressed: s.busy ? null : s.chooseLocalFolder,
              child: Text(l.setupFolderChoose),
            ),
            Text(
              s.localPath ?? l.setupFolderNone,
              style: LsType.mono.copyWith(color: c.onSurface),
            ),
          ],
          if (s.busy) StepText(l.setupChecking),
          if (error != null)
            SetupError(
              state: error,
              cli: s.needsApply
                  ? null
                  : s.kind == StorageKind.s3
                  ? 'lemusync backend add s3'
                  : 'lemusync backend add fs',
            ),
        ],
      ),
      secondary: s.canGoBack
          ? WizardAction(label: l.setupBack, onPressed: s.goBack)
          : null,
      primary: WizardAction(
        label: l.setupProbe,
        onPressed: _ready && !s.busy ? _probe : null,
      ),
    );
  }
}
