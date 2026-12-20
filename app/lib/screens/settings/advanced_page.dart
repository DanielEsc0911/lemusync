import 'package:flutter/material.dart';

import '../../app/app_scope.dart';
import '../../design/components/confirm_dialog.dart';
import '../../design/icons.dart';
import '../../design/tokens/colors.g.dart';
import '../../design/tokens/size.g.dart';
import '../../design/tokens/space.g.dart';
import '../../design/tokens/type.g.dart';
import '../../l10n/generated/app_localizations.dart';
import '../call_error.dart';
import '../connection_gate.dart';
import 'advanced_controller.dart';

/// Settings > Advanced: theme (applies live), the two sync settings (asked
/// first), and a read-only list of every config value.
class AdvancedPage extends StatefulWidget {
  const AdvancedPage({super.key});

  @override
  State<AdvancedPage> createState() => _AdvancedPageState();
}

class _AdvancedPageState extends State<AdvancedPage> {
  AdvancedController? _adv;
  final _ttl = TextEditingController();
  bool _ttlInvalid = false;
  bool _ttlSeeded = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _adv ??= AdvancedController(AppScope.of(context))..load();
  }

  @override
  void dispose() {
    _adv?.dispose();
    _ttl.dispose();
    super.dispose();
  }

  Future<bool> _confirm(String key, String value) {
    final l = AppLocalizations.of(context);
    return ConfirmDialog.show(
      context,
      title: l.settingsAdvancedConfirmTitle,
      body: l.settingsAdvancedConfirmBody(key, value),
      confirmLabel: l.settingsAdvancedConfirm,
    );
  }

  Future<void> _saveTtl() async {
    final n = AdvancedController.parseTtl(_ttl.text);
    setState(() => _ttlInvalid = n == null);
    if (n == null) return;
    if (await _confirm('leases.ttl_secs', '$n')) await _adv!.setTtl('$n');
  }

  Future<void> _policy(String v) async {
    if (v == _adv!.conflictPolicy) return;
    if (await _confirm('conflict_policy', v)) await _adv!.setConflictPolicy(v);
  }

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final c = Theme.of(context).extension<LsColors>()!;
    final adv = _adv!;
    String themeName(String t) => switch (t) {
      'light' => l.settingsAdvancedThemeLight,
      'dark' => l.settingsAdvancedThemeDark,
      'hc-light' => l.settingsAdvancedThemeHcLight,
      'hc-dark' => l.settingsAdvancedThemeHcDark,
      _ => l.settingsAdvancedThemeSystem,
    };
    String policyName(String p) => p == 'newest'
        ? l.settingsAdvancedPolicyNewest
        : l.settingsAdvancedPolicyAsk;
    return ConnectionGate(
      child: ListenableBuilder(
        listenable: adv,
        builder: (context, _) {
          if (adv.loaded && !_ttlSeeded) {
            _ttlSeeded = true;
            _ttl.text = adv.ttl;
          }
          final enabled = adv.loaded && !adv.busy;
          final error = adv.error;
          final loadError = adv.loadError;
          Widget option({
            required Key key,
            required String label,
            required bool selected,
            required VoidCallback? onTap,
          }) => Semantics(
            button: true,
            inMutuallyExclusiveGroup: true,
            selected: selected,
            label: label,
            excludeSemantics: true,
            onTap: onTap,
            child: InkWell(
              key: key,
              onTap: onTap,
              child: ConstrainedBox(
                constraints: const BoxConstraints(minHeight: LsSize.target),
                child: Row(
                  spacing: LsSpace.md,
                  children: [
                    SizedBox(
                      width: LsSize.iconMd,
                      child: selected
                          ? Icon(
                              LsIcons.check,
                              size: LsSize.iconMd,
                              color: c.accent,
                            )
                          : null,
                    ),
                    Expanded(
                      child: Text(
                        label,
                        style: LsType.body.copyWith(color: c.onSurface),
                      ),
                    ),
                  ],
                ),
              ),
            ),
          );
          return ListView(
            padding: const EdgeInsets.all(LsSpace.lg),
            children: [
              Text(
                l.settingsAdvancedBody,
                style: LsType.body.copyWith(color: c.onSurfaceMuted),
              ),
              const SizedBox(height: LsSpace.md),
              Text(l.settingsAdvancedTheme, style: LsType.title),
              for (final t in AdvancedController.themes)
                option(
                  key: ValueKey('theme-$t'),
                  label: themeName(t),
                  selected: adv.loaded && adv.theme == t,
                  onTap: enabled ? () => adv.setTheme(t) : null,
                ),
              const SizedBox(height: LsSpace.lg),
              Text(l.settingsAdvancedSync, style: LsType.title),
              const SizedBox(height: LsSpace.sm),
              Wrap(
                spacing: LsSpace.sm,
                runSpacing: LsSpace.sm,
                crossAxisAlignment: WrapCrossAlignment.start,
                children: [
                  ConstrainedBox(
                    constraints: const BoxConstraints(
                      maxWidth: LsSize.cardMaxWidth,
                    ),
                    child: TextField(
                      key: const ValueKey('ttl-field'),
                      controller: _ttl,
                      keyboardType: TextInputType.number,
                      decoration: InputDecoration(
                        labelText: l.settingsAdvancedTtl,
                        helperText: l.settingsAdvancedTtlHelp,
                        errorText: _ttlInvalid
                            ? l.settingsAdvancedTtlInvalid
                            : null,
                      ),
                      onSubmitted: (_) => enabled ? _saveTtl() : null,
                    ),
                  ),
                  FilledButton(
                    key: const ValueKey('ttl-save'),
                    onPressed: enabled ? _saveTtl : null,
                    child: Text(l.settingsEmulatorsSave),
                  ),
                ],
              ),
              const SizedBox(height: LsSpace.md),
              Text(l.settingsAdvancedPolicy, style: LsType.label),
              for (final p in AdvancedController.policies)
                option(
                  key: ValueKey('policy-$p'),
                  label: policyName(p),
                  selected: adv.loaded && adv.conflictPolicy == p,
                  onTap: enabled ? () => _policy(p) : null,
                ),
              const SizedBox(height: LsSpace.lg),
              MergeSemantics(
                child: InkWell(
                  onTap: enabled
                      ? () => adv.setArtDownload(!adv.artDownload)
                      : null,
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(minHeight: LsSize.target),
                    child: Row(
                      spacing: LsSpace.md,
                      children: [
                        Expanded(
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Text(
                                l.settingsAdvancedArt,
                                style: LsType.body.copyWith(color: c.onSurface),
                              ),
                              Text(
                                l.settingsAdvancedArtHelp,
                                style: LsType.body.copyWith(
                                  color: c.onSurfaceMuted,
                                ),
                              ),
                            ],
                          ),
                        ),
                        Switch(
                          key: const ValueKey('art-download'),
                          value: adv.artDownload,
                          onChanged: enabled ? adv.setArtDownload : null,
                        ),
                      ],
                    ),
                  ),
                ),
              ),
              if (error != null) ...[
                const SizedBox(height: LsSpace.md),
                SetupError(
                  state: error,
                  cli: 'lemusync config set <key> <value>',
                ),
              ],
              const SizedBox(height: LsSpace.lg),
              Text(l.settingsAdvancedAll, style: LsType.title),
              const SizedBox(height: LsSpace.sm),
              if (loadError != null) ...[
                SetupError(state: loadError, cli: 'lemusync config list'),
                const SizedBox(height: LsSpace.md),
                FilledButton(onPressed: adv.load, child: Text(l.actionRetry)),
              ] else if (adv.loaded && adv.entries.isEmpty)
                Text(l.settingsAdvancedAllNone, style: LsType.body)
              else
                for (final (k, v) in adv.entries)
                  Padding(
                    key: ValueKey('cfg-$k'),
                    padding: const EdgeInsets.symmetric(vertical: LsSpace.xs),
                    child: Semantics(
                      label: '$k: $v',
                      excludeSemantics: true,
                      child: Wrap(
                        spacing: LsSpace.md,
                        children: [
                          Text(
                            k,
                            style: LsType.mono.copyWith(
                              color: c.onSurfaceMuted,
                            ),
                          ),
                          Text(
                            v,
                            style: LsType.mono.copyWith(color: c.onSurface),
                          ),
                        ],
                      ),
                    ),
                  ),
            ],
          );
        },
      ),
    );
  }
}
