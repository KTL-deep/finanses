package com.familyfinance.local

import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.PackageInfo
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.content.FileProvider
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.annotation.InvokeArg
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin
import java.io.File
import java.security.MessageDigest

@InvokeArg
class InstallArgs { lateinit var path: String }

@TauriPlugin
class FinanceInstaller(private val activity: Activity): Plugin(activity) {
  @Suppress("DEPRECATION")
  private fun signers(info: PackageInfo): Set<String> {
    val signatures = if (Build.VERSION.SDK_INT >= 28) info.signingInfo?.apkContentsSigners else info.signatures
    return signatures.orEmpty().map { MessageDigest.getInstance("SHA-256").digest(it.toByteArray()).joinToString("") { b -> "%02x".format(b) } }.toSet()
  }
  @Suppress("DEPRECATION")
  @Command
  fun install(invoke: Invoke) {
    try {
      val args=invoke.parseArgs(InstallArgs::class.java)
      val file=File(args.path).canonicalFile
      val root=File(activity.cacheDir,"updates").canonicalFile
      if (file.parentFile!=root || !file.name.endsWith(".apk") || !file.isFile) { invoke.reject("Invalid update file");return }
      val pm=activity.packageManager
      val flags=if(Build.VERSION.SDK_INT>=28) PackageManager.GET_SIGNING_CERTIFICATES else PackageManager.GET_SIGNATURES
      val candidate=pm.getPackageArchiveInfo(file.absolutePath,flags) ?: run { invoke.reject("Invalid APK");return }
      val installed=pm.getPackageInfo(activity.packageName,flags)
      val cv=if(Build.VERSION.SDK_INT>=28)candidate.longVersionCode else candidate.versionCode.toLong()
      val iv=if(Build.VERSION.SDK_INT>=28)installed.longVersionCode else installed.versionCode.toLong()
      if(candidate.packageName!=activity.packageName || cv<=iv || signers(candidate).isEmpty() || signers(candidate)!=signers(installed)){invoke.reject("Wrong package, version or signer");return}
      if(Build.VERSION.SDK_INT>=26 && !pm.canRequestPackageInstalls()) {
        activity.startActivity(Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,Uri.parse("package:"+activity.packageName)))
        invoke.reject("Allow installation for Finanses and repeat the update after reopening")
        return
      }
      val uri=FileProvider.getUriForFile(activity,activity.packageName+".fileprovider",file)
      val intent=Intent(Intent.ACTION_INSTALL_PACKAGE).setData(uri).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
      activity.startActivity(intent)
      invoke.resolve()
    } catch (e: Exception) { invoke.reject("Cannot start package installer") }
  }
}
