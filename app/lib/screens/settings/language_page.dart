import 'package:flutter/material.dart';

import '../../app/app_scope.dart';
import '../../design/icons.dart';
import '../../design/tokens/colors.g.dart';
import '../../design/tokens/size.g.dart';
import '../../design/tokens/space.g.dart';
import '../../design/tokens/type.g.dart';
import '../../l10n/generated/app_localizations.dart';
import '../call_error.dart';
import '../connection_gate.dart';
import 'language_controller.dart';

/// Settings > Language: system, English or Spanish; applies at once.
class LanguagePage extends StatefulWidget {
  const LanguagePage({super.key});

  @override
  State<LanguagePage> createState() => _LanguagePageState();
}

class _LanguagePageState extends State<LanguagePage> {
  LanguageController? _language;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _language ??= LanguageController(AppScope.of(context))..load();
  }

  @override
  void dispose() {
    _language?.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final c = Theme.of(context).extension<LsColors>()!;
    final lang = _language!;
    return ConnectionGate(
      child: ListenableBuilder(
        listenable: lang,
        builder: (context, _) {
          final error = lang.error;
          final enabled = lang.loaded && !lang.busy;
          final loadError = lang.loadError;
          String name(UiLanguage u) => switch (u) {
            UiLanguage.system => l.settingsLanguageSystem,
            UiLanguage.en => l.settingsLanguageEnglish,
            UiLanguage.es => l.settingsLanguageSpanish,
          };
          return ListView(
            padding: const EdgeInsets.all(LsSpace.lg),
            children: [
              Text(
                l.settingsLanguageBody,
                style: LsType.body.copyWith(color: c.onSurfaceMuted),
              ),
              const SizedBox(height: LsSpace.md),
              for (final u in UiLanguage.values)
                Semantics(
                  button: true,
                  inMutuallyExclusiveGroup: true,
                  selected: lang.loaded && u == lang.current,
                  label: name(u),
                  excludeSemantics: true,
                  onTap: enabled ? () => lang.choose(u) : null,
                  child: InkWell(
                    onTap: enabled ? () => lang.choose(u) : null,
                    child: ConstrainedBox(
                      constraints: const BoxConstraints(
                        minHeight: LsSize.target,
                      ),
                      child: Row(
                        spacing: LsSpace.md,
                        children: [
                          SizedBox(
                            width: LsSize.iconMd,
                            child: lang.loaded && u == lang.current
                                ? Icon(
                                    LsIcons.check,
                                    size: LsSize.iconMd,
                                    color: c.accent,
                                  )
                                : null,
                          ),
                          Expanded(
                            child: Text(
                              name(u),
                              style: LsType.body.copyWith(color: c.onSurface),
                            ),
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
              if (loadError != null) ...[
                const SizedBox(height: LsSpace.md),
                SetupError(
                  state: loadError,
                  cli: 'lemusync config get ui.language',
                ),
                const SizedBox(height: LsSpace.md),
                Align(
                  alignment: AlignmentDirectional.centerStart,
                  child: FilledButton(
                    onPressed: lang.load,
                    child: Text(l.actionRetry),
                  ),
                ),
              ],
              if (error != null) ...[
                const SizedBox(height: LsSpace.md),
                SetupError(
                  state: error,
                  cli: 'lemusync config set ui.language <system|en|es>',
                ),
              ],
            ],
          );
        },
      ),
    );
  }
}
