import 'package:flutter/material.dart';

import '../../app/app_scope.dart';
import '../../design/tokens/colors.g.dart';
import '../../design/tokens/size.g.dart';
import '../../design/tokens/space.g.dart';
import '../../design/tokens/type.g.dart';
import '../../l10n/generated/app_localizations.dart';
import '../call_error.dart';
import '../connection_gate.dart';
import 'notifications_controller.dart';

/// Settings > Notifications: a master switch and one switch per class.
class NotificationsPage extends StatefulWidget {
  const NotificationsPage({super.key});

  @override
  State<NotificationsPage> createState() => _NotificationsPageState();
}

class _NotificationsPageState extends State<NotificationsPage> {
  NotificationsController? _ctl;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _ctl ??= NotificationsController(AppScope.of(context).link)..load();
  }

  @override
  void dispose() {
    _ctl?.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final c = Theme.of(context).extension<LsColors>()!;
    final ctl = _ctl!;
    final rows = <(String, String, String)>[
      (
        notificationMaster,
        l.settingsNotificationsMaster,
        l.settingsNotificationsMasterBody,
      ),
      (
        'conflict_detected',
        l.settingsNotificationsConflict,
        l.settingsNotificationsConflictBody,
      ),
      (
        'lease_warning',
        l.settingsNotificationsLease,
        l.settingsNotificationsLeaseBody,
      ),
      (
        'remote_newer',
        l.settingsNotificationsRemoteNewer,
        l.settingsNotificationsRemoteNewerBody,
      ),
    ];
    return ConnectionGate(
      child: ListenableBuilder(
        listenable: ctl,
        builder: (context, _) {
          final error = ctl.error;
          final loadError = ctl.loadError;
          return Align(
            alignment: AlignmentDirectional.topStart,
            child: ConstrainedBox(
              constraints: const BoxConstraints(
                maxWidth: LsSize.breakpointMedium,
              ),
              child: ListView(
                padding: const EdgeInsets.all(LsSpace.lg),
                children: [
                  Text(
                    l.settingsNotificationsBody,
                    style: LsType.body.copyWith(color: c.onSurfaceMuted),
                  ),
                  const SizedBox(height: LsSpace.md),
                  if (ctl.loaded)
                    for (final (key, title, hint) in rows)
                      Padding(
                        padding: EdgeInsetsDirectional.only(
                          start: key == notificationMaster ? 0 : LsSpace.md,
                        ),
                        child: _Row(
                          switchKey: ValueKey('notif-$key'),
                          title: title,
                          hint: hint,
                          value: ctl.value(key),
                          onChanged:
                              !ctl.busy &&
                                  (key == notificationMaster ||
                                      ctl.classesEnabled)
                              ? (_) => ctl.toggle(key)
                              : null,
                        ),
                      ),
                  if (loadError != null) ...[
                    SetupError(
                      state: loadError,
                      cli: 'lemusync config get notifications.enabled',
                    ),
                    const SizedBox(height: LsSpace.md),
                    Align(
                      alignment: AlignmentDirectional.centerStart,
                      child: FilledButton(
                        onPressed: ctl.load,
                        child: Text(l.actionRetry),
                      ),
                    ),
                  ],
                  if (error != null) ...[
                    const SizedBox(height: LsSpace.md),
                    SetupError(
                      state: error,
                      cli: 'lemusync config set notifications.<key> <true|false>',
                    ),
                  ],
                ],
              ),
            ),
          );
        },
      ),
    );
  }
}

class _Row extends StatelessWidget {
  const _Row({
    required this.switchKey,
    required this.title,
    required this.hint,
    required this.value,
    required this.onChanged,
  });

  final Key switchKey;
  final String title;
  final String hint;
  final bool value;
  final ValueChanged<bool>? onChanged;

  @override
  Widget build(BuildContext context) {
    final c = Theme.of(context).extension<LsColors>()!;
    final off = onChanged == null;
    return MergeSemantics(
      child: ConstrainedBox(
        constraints: const BoxConstraints(minHeight: LsSize.target),
        child: Padding(
          padding: const EdgeInsets.symmetric(vertical: LsSpace.xs),
          child: Row(
            spacing: LsSpace.md,
            children: [
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      title,
                      style: LsType.body.copyWith(
                        color: off ? c.onSurfaceMuted : c.onSurface,
                      ),
                    ),
                    Text(
                      hint,
                      style: LsType.body.copyWith(color: c.onSurfaceMuted),
                    ),
                  ],
                ),
              ),
              Switch(key: switchKey, value: value, onChanged: onChanged),
            ],
          ),
        ),
      ),
    );
  }
}
