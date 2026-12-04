//! Unmounting and ejecting through UDisks2 on the system bus, the way desktop file managers do.

use super::DeviceError;
use std::collections::HashMap;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedObjectPath, Value};

const SERVICE: &str = "org.freedesktop.UDisks2";
const NO_DRIVE: &str = "/";

type Options<'a> = HashMap<&'a str, Value<'a>>;

pub(super) fn unmount(device_node: &str) -> Result<(), DeviceError> {
    let connection = Connection::system().map_err(reason)?;
    let block = resolve(&connection, device_node)?;
    unmount_block(&connection, &block)
}

/// Unmounts, then ejects the disk or powers it off, as a file manager does for a stick.
pub(super) fn eject(device_node: &str) -> Result<(), DeviceError> {
    let connection = Connection::system().map_err(reason)?;
    let block = resolve(&connection, device_node)?;
    unmount_block(&connection, &block)?;
    let drive: OwnedObjectPath = proxy(&connection, &block, "Block")?
        .get_property("Drive")
        .map_err(reason)?;
    if drive.as_str() == NO_DRIVE {
        return Ok(());
    }
    let drive = proxy(&connection, &drive, "Drive")?;
    let method = if property(&drive, "Ejectable")? {
        "Eject"
    } else if property(&drive, "CanPowerOff")? {
        "PowerOff"
    } else {
        return Ok(());
    };
    drive.call(method, &(Options::new(),)).map_err(reason)
}

fn property(drive: &Proxy<'_>, name: &str) -> Result<bool, DeviceError> {
    drive.get_property(name).map_err(reason)
}

fn unmount_block(connection: &Connection, block: &OwnedObjectPath) -> Result<(), DeviceError> {
    let filesystem = proxy(connection, block, "Filesystem")?;
    filesystem
        .call("Unmount", &(Options::new(),))
        .map_err(reason)
}

fn resolve(connection: &Connection, device_node: &str) -> Result<OwnedObjectPath, DeviceError> {
    let manager = Proxy::new(
        connection,
        SERVICE,
        "/org/freedesktop/UDisks2/Manager",
        "org.freedesktop.UDisks2.Manager",
    )
    .map_err(reason)?;
    let spec = Options::from([("path", Value::from(device_node))]);
    let found: Vec<OwnedObjectPath> = manager
        .call("ResolveDevice", &(spec, Options::new()))
        .map_err(reason)?;
    found
        .into_iter()
        .next()
        .ok_or_else(|| DeviceError::new(format!("{device_node} is not known to the disk service")))
}

fn proxy<'a>(
    connection: &Connection,
    path: &'a OwnedObjectPath,
    interface: &str,
) -> Result<Proxy<'a>, DeviceError> {
    Proxy::new(
        connection,
        SERVICE,
        path.as_ref(),
        format!("org.freedesktop.UDisks2.{interface}"),
    )
    .map_err(reason)
}

/// D-Bus errors carry the disk service's own sentence ("target is busy"); that is what the user needs.
fn reason(err: zbus::Error) -> DeviceError {
    match err {
        zbus::Error::MethodError(_, Some(description), _) => DeviceError::new(description),
        other => DeviceError::new(other.to_string()),
    }
}
