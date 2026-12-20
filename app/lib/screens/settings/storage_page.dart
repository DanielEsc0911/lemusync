import 'package:flutter/material.dart';

import '../../app/app_scope.dart';
import '../../design/components/ls_surface.dart';
import '../../design/icons.dart';
import '../../design/status.dart';
import '../../design/tokens/colors.g.dart';
import '../../design/tokens/size.g.dart';
import '../../design/tokens/space.g.dart';
import '../../design/tokens/type.g.dart';
import '../../l10n/generated/app_localizations.dart';
import '../call_error.dart';
import '../command_line.dart';
import '../connection_gate.dart';
import 'storage_controller.dart';

/// Settings > Storage: the current backend (read only, `backend.*` belongs to
/// `backend add`), its health with a "Test connection" probe, and a note that
/// changing provider arrives later (decision 5 of the 3d plan).
class StoragePage extends StatefulWidget {
  const StoragePage({super.key});

  @override
  State<StoragePage> createState() => _StoragePageState();
}

class _StoragePageState extends State<StoragePage> {
  StorageController? _storage;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _storage ??= StorageController(AppScope.of(context).link)..load();
  }

  @override
  void dispose() {
    _storage?.dispose();
    super.dispose();
  }

  String _kind(AppLocalizations l, String kind) => switch (kind) {
    's3' => l.settingsStorageKindS3,
    'gdrive' => l.settingsStorageKindGdrive,
    'fs' => l.settingsStorageKindFs,
    _ => l.settingsStorageKindOther(kind),
  };

  String _field(AppLocalizations l, String f) => switch (f) {
    'endpoint' => l.settingsStorageFieldEndpoint,
    'bucket' => l.settingsStorageFieldBucket,
    'region' => l.settingsStorageFieldRegion,
    'root' => l.settingsStorageFieldRoot,
    _ => l.settingsStorageFieldPath,
  };

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final c = Theme.of(context).extension<LsColors>()!;
    final s = _storage!;
    return ConnectionGate(
      child: ListenableBuilder(
        listenable: s,
        builder: (context, _) {
          final info = s.info;
          final loadError = s.loadError;
          return ListView(
            padding: const EdgeInsets.all(LsSpace.lg),
            children: [
              Text(
                l.settingsStorageBody,
                style: LsType.body.copyWith(color: c.onSurfaceMuted),
              ),
              const SizedBox(height: LsSpace.md),
              if (loadError != null) ...[
                SetupError(
                  state: loadError,
                  cli: 'lemusync config get backend',
                ),
                const SizedBox(height: LsSpace.md),
                Align(
                  alignment: AlignmentDirectional.centerStart,
                  child: FilledButton(
                    onPressed: s.load,
                    child: Text(l.actionRetry),
                  ),
                ),
              ] else if (s.loaded && info == null)
                Text(l.settingsStorageNone, style: LsType.body)
              else if (info != null) ...[
                LsSurface(
                  level: LsSurfaceLevel.raised,
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    spacing: LsSpace.md,
                    children: [
                      _Row(
                        label: l.settingsStorageProvider,
                        value: _kind(l, info.kind),
                        icon: LsIcons.cloud,
                      ),
                      for (final e in info.fields.entries)
                        _Row(label: _field(l, e.key), value: e.value),
                    ],
                  ),
                ),
                const SizedBox(height: LsSpace.lg),
                Text(l.settingsStorageHealth, style: LsType.title),
                const SizedBox(height: LsSpace.sm),
                _Health(storage: s),
                const SizedBox(height: LsSpace.md),
                Align(
                  alignment: AlignmentDirectional.centerStart,
                  child: FilledButton(
                    onPressed: s.probing ? null : s.probe,
                    child: Text(l.settingsStorageTest),
                  ),
                ),
                const SizedBox(height: LsSpace.lg),
                Text(
                  l.settingsStorageReadOnly,
                  style: LsType.caption.copyWith(color: c.onSurfaceMuted),
                ),
                const SizedBox(height: LsSpace.sm),
                const CommandLine(command: 'lemusync backend add …'),
              ],
              const SizedBox(height: LsSpace.lg),
              Text(l.settingsStorageChange, style: LsType.title),
              const SizedBox(height: LsSpace.xs),
              Text(
                l.settingsStorageChangeNote,
                style: LsType.body.copyWith(color: c.onSurfaceMuted),
              ),
            ],
          );
        },
      ),
    );
  }
}

class _Row extends StatelessWidget {
  const _Row({required this.label, required this.value, this.icon});

  final String label;
  final String value;
  final IconData? icon;

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final c = Theme.of(context).extension<LsColors>()!;
    return Semantics(
      label: l.settingsStorageFieldSemantics(label, value),
      excludeSemantics: true,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(label, style: LsType.caption.copyWith(color: c.onSurfaceMuted)),
          Row(
            spacing: LsSpace.sm,
            children: [
              if (icon != null)
                Icon(icon, size: LsSize.iconSm, color: c.onSurface),
              Flexible(
                child: Text(
                  value,
                  style: LsType.body.copyWith(color: c.onSurface),
                ),
              ),
            ],
          ),
        ],
      ),
    );
  }
}

class _Health extends StatelessWidget {
  const _Health({required this.storage});

  final StorageController storage;

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final c = Theme.of(context).extension<LsColors>()!;
    if (storage.probing) {
      return Semantics(
        liveRegion: true,
        child: Text(l.settingsStorageChecking, style: LsType.body),
      );
    }
    final failure = storage.failure;
    if (failure != null) {
      return SetupError(state: failure, cli: 'lemusync doctor');
    }
    if (storage.healthy) {
      return Semantics(
        liveRegion: true,
        child: Row(
          spacing: LsSpace.sm,
          children: [
            Icon(
              LsStatus.synced.icon,
              size: LsSize.iconSm,
              color: LsStatus.synced.color(c),
            ),
            Expanded(
              child: Text(
                l.settingsStorageHealthy,
                style: LsType.body.copyWith(color: c.onSurface),
              ),
            ),
          ],
        ),
      );
    }
    return Text(
      l.settingsStorageNotChecked,
      style: LsType.body.copyWith(color: c.onSurfaceMuted),
    );
  }
}
