import 'package:flutter/material.dart';

import '../../app/app_scope.dart';
import '../../bridge/link/setup_model.dart' show InstallDto;
import '../../design/components/confirm_dialog.dart';
import '../../design/icons.dart';
import '../../design/tokens/colors.g.dart';
import '../../design/tokens/size.g.dart';
import '../../design/tokens/space.g.dart';
import '../../design/tokens/type.g.dart';
import '../../l10n/generated/app_localizations.dart';
import '../call_error.dart';
import '../connection_gate.dart';
import 'emulators_controller.dart';

/// Settings > Emulators: what the scan resolved, the grants, per-emulator
/// folder overrides and extra game folders, and the add-a-folder flow (a
/// grant only after the user confirms, B2).
class EmulatorsPage extends StatefulWidget {
  const EmulatorsPage({super.key});

  @override
  State<EmulatorsPage> createState() => _EmulatorsPageState();
}

class _EmulatorsPageState extends State<EmulatorsPage> {
  EmulatorsController? _emulators;
  final Map<String, TextEditingController> _root = {};
  final Map<String, TextEditingController> _dir = {};

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _emulators ??= EmulatorsController(AppScope.of(context).link)..load();
  }

  @override
  void dispose() {
    _emulators?.dispose();
    for (final t in [..._root.values, ..._dir.values]) {
      t.dispose();
    }
    super.dispose();
  }

  TextEditingController _rootField(String id, String? current) =>
      _root.putIfAbsent(id, () => TextEditingController(text: current ?? ''));

  TextEditingController _dirField(String id) =>
      _dir.putIfAbsent(id, TextEditingController.new);

  Future<void> _pickInto(TextEditingController into) async {
    final dir = await AppScope.pickerOf(context)?.pickDirectory();
    if (dir != null && mounted) into.text = dir;
  }

  Future<void> _add() async {
    final dir = await AppScope.pickerOf(context)?.pickDirectory();
    if (dir == null || !mounted) return;
    final l = AppLocalizations.of(context);
    final yes = await ConfirmDialog.show(
      context,
      title: l.settingsEmulatorsAddTitle,
      body: l.settingsEmulatorsAddBody(dir),
      confirmLabel: l.settingsEmulatorsAddConfirm,
    );
    if (yes) await _emulators!.grant(dir);
  }

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final c = Theme.of(context).extension<LsColors>()!;
    final em = _emulators!;
    return ConnectionGate(
      child: ListenableBuilder(
        listenable: em,
        builder: (context, _) {
          final error = em.error;
          return ListView(
            padding: const EdgeInsets.all(LsSpace.lg),
            children: [
              Text(
                l.settingsEmulatorsBody,
                style: LsType.body.copyWith(color: c.onSurfaceMuted),
              ),
              const SizedBox(height: LsSpace.xl),
              Text(l.settingsEmulatorsGrants, style: LsType.title),
              const SizedBox(height: LsSpace.xs),
              if (em.grants.isEmpty)
                Text(l.settingsEmulatorsGrantsNone, style: LsType.body)
              else
                for (final g in em.grants)
                  Text(g, style: LsType.mono.copyWith(color: c.onSurface)),
              const SizedBox(height: LsSpace.md),
              Align(
                alignment: AlignmentDirectional.centerStart,
                child: OutlinedButton.icon(
                  key: const ValueKey('add-emulator'),
                  onPressed: em.busy ? null : _add,
                  icon: const Icon(LsIcons.folder, size: LsSize.iconSm),
                  label: Text(l.settingsEmulatorsAdd),
                ),
              ),
              if (error != null) ...[
                const SizedBox(height: LsSpace.md),
                SetupError(
                  state: error,
                  cli: 'lemusync config set emulators.<id>.root <path>',
                ),
              ],
              const SizedBox(height: LsSpace.xl),
              if (!em.loaded)
                Text(l.settingsEmulatorsLoading, style: LsType.body)
              else if (em.installs.isEmpty)
                Text(l.settingsEmulatorsNone, style: LsType.body)
              else
                for (final i in em.installs) _install(context, em, i, l, c),
            ],
          );
        },
      ),
    );
  }

  Widget _install(
    BuildContext context,
    EmulatorsController em,
    InstallDto i,
    AppLocalizations l,
    LsColors c,
  ) {
    final id = i.emulator;
    final root = _rootField(id, em.rootOf(id));
    final dir = _dirField(id);
    return Padding(
      padding: const EdgeInsets.only(bottom: LsSpace.xl),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        spacing: LsSpace.sm,
        children: [
          Text(id, style: LsType.title),
          Text(
            i.base,
            style: LsType.mono.copyWith(
              color: i.granted || !i.needsGrant.contains(i.base)
                  ? c.onSurface
                  : c.danger,
            ),
          ),
          Text(
            i.granted
                ? l.settingsEmulatorsInGrant
                : l.settingsEmulatorsNotGranted,
            style: LsType.caption.copyWith(
              color: i.granted ? c.onSurfaceMuted : c.danger,
            ),
          ),
          for (final g in i.needsGrant.where((g) => g != i.base))
            Text(g, style: LsType.mono.copyWith(color: c.danger)),
          _pathRow(
            field: TextField(
              key: ValueKey('root-$id'),
              controller: root,
              decoration: InputDecoration(labelText: l.settingsEmulatorsRoot),
            ),
            browse: () => _pickInto(root),
            save: FilledButton(
              key: ValueKey('root-save-$id'),
              onPressed: em.busy ? null : () => em.setRoot(id, root.text),
              child: Text(l.settingsEmulatorsSave),
            ),
            l: l,
          ),
          if (em.rootOf(id) != null)
            Align(
              alignment: AlignmentDirectional.centerStart,
              child: TextButton(
                onPressed: em.busy
                    ? null
                    : () async {
                        if (await em.clearRoot(id)) root.clear();
                      },
                child: Text(l.settingsEmulatorsReset),
              ),
            ),
          Text(l.settingsEmulatorsGameDirs, style: LsType.label),
          for (final d in em.gameDirsOf(id))
            Row(
              children: [
                Expanded(
                  child: Text(
                    d,
                    style: LsType.mono.copyWith(color: c.onSurface),
                  ),
                ),
                IconButton(
                  tooltip: l.settingsEmulatorsGameDirRemove(d),
                  constraints: const BoxConstraints(
                    minWidth: LsSize.target,
                    minHeight: LsSize.target,
                  ),
                  onPressed: em.busy ? null : () => em.removeGameDir(id, d),
                  icon: const Icon(LsIcons.close, size: LsSize.iconSm),
                ),
              ],
            ),
          _pathRow(
            field: TextField(
              key: ValueKey('dir-$id'),
              controller: dir,
              decoration: InputDecoration(
                labelText: l.settingsEmulatorsGameDirAdd,
              ),
            ),
            browse: () => _pickInto(dir),
            save: FilledButton(
              key: ValueKey('dir-add-$id'),
              onPressed: em.busy
                  ? null
                  : () async {
                      if (await em.addGameDir(id, dir.text)) dir.clear();
                    },
              child: Text(l.settingsEmulatorsGameDirAdd),
            ),
            l: l,
          ),
        ],
      ),
    );
  }

  Widget _pathRow({
    required Widget field,
    required VoidCallback browse,
    required Widget save,
    required AppLocalizations l,
  }) => Wrap(
    spacing: LsSpace.sm,
    runSpacing: LsSpace.sm,
    crossAxisAlignment: WrapCrossAlignment.center,
    children: [
      ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: LsSize.cardMaxWidth),
        child: field,
      ),
      IconButton(
        tooltip: l.settingsEmulatorsBrowse,
        constraints: const BoxConstraints(
          minWidth: LsSize.target,
          minHeight: LsSize.target,
        ),
        onPressed: browse,
        icon: const Icon(LsIcons.folder, size: LsSize.iconMd),
      ),
      save,
    ],
  );
}
