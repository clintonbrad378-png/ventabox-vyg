package com.jrr.ventaboxinventory

import android.app.Activity
import android.bluetooth.BluetoothAdapter
import android.bluetooth.BluetoothDevice
import android.bluetooth.BluetoothManager
import android.bluetooth.BluetoothSocket
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.util.Base64
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import app.tauri.Logger
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.IOException
import java.util.UUID

private val UUID_SPP: UUID = UUID.fromString("00001101-0000-1000-8000-00805F9B34FB")
private const val CODIGO_PERMISO_BT = 9010

@InvokeArg
class DatosImprimir {
  var direccion: String? = null
  var datos: String? = null
}

/** Acción a retomar cuando el usuario concede el permiso de Bluetooth. */
class AccionPendiente(
  val invoke: Invoke,
  val continuar: () -> Unit
)

@TauriPlugin
class ImpresoraBtPlugin(private val activity: Activity) : Plugin(activity) {

  companion object {
    private var pendiente: AccionPendiente? = null

    @JvmStatic
    fun onPermissionsResult(codigo: Int, resultados: IntArray) {
      if (codigo != CODIGO_PERMISO_BT) return
      val accion = pendiente ?: return
      pendiente = null
      val ok = resultados.isNotEmpty() && resultados[0] == PackageManager.PERMISSION_GRANTED
      if (ok) {
        accion.continuar()
      } else {
        accion.invoke.reject("Permiso de Bluetooth denegado. Actívalo en los ajustes de la app.")
      }
    }
  }

  private val adapter: BluetoothAdapter?
    get() {
      val manager = activity.getSystemService(Context.BLUETOOTH_SERVICE) as? BluetoothManager
      return manager?.adapter
    }

  private fun conectable(): Boolean {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) return true
    return ContextCompat.checkSelfPermission(
      activity,
      android.Manifest.permission.BLUETOOTH_CONNECT
    ) == PackageManager.PERMISSION_GRANTED
  }

  private fun nombreDispositivo(d: BluetoothDevice): String {
    return try {
      d.name ?: d.address
    } catch (_: SecurityException) {
      d.address
    }
  }

  private fun asegurarPermiso(invoke: Invoke, continuar: () -> Unit): Boolean {
    if (conectable()) return true
    pendiente = AccionPendiente(invoke, continuar)
    ActivityCompat.requestPermissions(
      activity,
      arrayOf(android.Manifest.permission.BLUETOOTH_CONNECT),
      CODIGO_PERMISO_BT
    )
    return false
  }

  @Command
  fun listar(invoke: Invoke) {
    try {
      val a = adapter
      if (a == null) {
        invoke.reject("Este teléfono no tiene Bluetooth")
        return
      }
      if (a.state != BluetoothAdapter.STATE_ON) {
        invoke.reject("El Bluetooth del teléfono está apagado. Ábrelo desde los ajustes rápidos.")
        return
      }
      if (!asegurarPermiso(invoke) { listarAhora(invoke, a) }) return
      listarAhora(invoke, a)
    } catch (e: Exception) {
      Logger.error("listar BT fallo", e)
      invoke.reject(e.message ?: "No se pudieron listar las impresoras")
    }
  }

  private fun listarAhora(invoke: Invoke, a: BluetoothAdapter) {
    val lista = JSArray()
    val emparejados: Set<BluetoothDevice> = try {
      a.bondedDevices ?: emptySet()
    } catch (_: SecurityException) {
      emptySet()
    }
    for (d in emparejados) {
      val item = JSObject()
      item.put("nombre", nombreDispositivo(d))
      item.put("address", d.address)
      lista.put(item)
    }
    val resp = JSObject()
    resp.put("dispositivos", lista)
    invoke.resolve(resp)
  }

  @Command
  fun imprimir(invoke: Invoke) {
    try {
      val args = invoke.parseArgs(DatosImprimir::class.java)
      val direccion = args.direccion ?: throw IllegalArgumentException("Falta la direccion de la impresora")
      val base64 = args.datos ?: throw IllegalArgumentException("Faltan los datos del ticket")
      if (!asegurarPermiso(invoke) { lanzarImpresion(direccion, base64, invoke) }) return
      lanzarImpresion(direccion, base64, invoke)
    } catch (e: Exception) {
      Logger.error("imprimir BT fallo", e)
      invoke.reject(e.message ?: "No se pudo imprimir")
    }
  }

  private fun lanzarImpresion(direccion: String, base64: String, invoke: Invoke) {
    val a = adapter
    if (a == null) {
      invoke.reject("Este teléfono no tiene Bluetooth")
      return
    }
    val dispositivo = try {
      a.getRemoteDevice(direccion)
    } catch (e: IllegalArgumentException) {
      invoke.reject("La direccion de la impresora no es válida")
      return
    }
    val bytes = try {
      Base64.decode(base64, Base64.DEFAULT)
    } catch (e: Exception) {
      invoke.reject("El ticket no se pudo preparar para enviar")
      return
    }
    Thread {
      try {
        conectarEEnviar(dispositivo, bytes)
        activity.runOnUiThread {
          invoke.resolve(JSObject().put("ok", true))
        }
      } catch (e: Exception) {
        Logger.error("envio BT fallo", e)
        activity.runOnUiThread {
          invoke.reject(mensajeConexion(e))
        }
      }
    }.start()
  }

  private fun mensajeConexion(e: Exception): String {
    return when {
      e is SecurityException ->
        "Permiso de Bluetooth denegado. Actívalo en los ajustes de la app."
      e.message?.contains("read failed, socket might closed", ignoreCase = true) == true ->
        "La impresora rechazó la conexión. Apágala y enciéndela de nuevo, y confirma que está encendida con papel."
      else ->
        "No se conectó con la impresora por Bluetooth: ${e.message ?: "fallo desconocido"}"
    }
  }

  private fun conectarEEnviar(dispositivo: BluetoothDevice, bytes: ByteArray) {
    val socket: BluetoothSocket = dispositivo.createRfcommSocketToServiceRecord(UUID_SPP)
    try {
      socket.connect()
      val salida = socket.outputStream
      salida.write(bytes)
      salida.flush()
      // Margen para que el UART de la impresora reciba el flujo antes de cerrar.
      Thread.sleep(250)
      socket.close()
    } catch (e: IOException) {
      try { socket.close() } catch (_: IOException) {}
      throw e
    } catch (e: SecurityException) {
      try { socket.close() } catch (_: IOException) {}
      throw e
    }
  }
}
