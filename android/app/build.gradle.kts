plugins { id("com.android.application"); id("org.jetbrains.kotlin.android"); id("org.jetbrains.kotlin.plugin.compose") }
android {
 namespace = "com.ampersandru.meetily.mobile"
 compileSdk = 35
 ndkVersion = "28.0.13004108"
 defaultConfig {
  applicationId = "com.ampersandru.meetily.mobile"
  minSdk = 29
  targetSdk = 35
  versionCode = 10
  versionName = "0.5.0-alpha.10"
  ndk { abiFilters += "arm64-v8a" }
  externalNativeBuild { cmake { arguments += "-DTINYASR_ROOT=" + (providers.gradleProperty("tinyasrRoot").orNull ?: ""); arguments += "-DTRANSCRIBE_ROOT=" + (providers.gradleProperty("transcribeRoot").orNull ?: "") } }
 }
 buildFeatures { compose = true; buildConfig = true }
 compileOptions { sourceCompatibility = JavaVersion.VERSION_17; targetCompatibility = JavaVersion.VERSION_17 }
 kotlinOptions { jvmTarget = "17" }
 externalNativeBuild { cmake { path = file("src/main/cpp/CMakeLists.txt"); version = "3.22.1" } }
 packaging { jniLibs { useLegacyPackaging = false } }
}
dependencies {
 implementation(files(providers.gradleProperty("sherpaAar").orNull ?: "missing-sherpa-runtime.aar"))
 implementation(platform("androidx.compose:compose-bom:2024.12.01"))
 implementation("androidx.activity:activity-compose:1.9.3")
 implementation("androidx.compose.material3:material3")
 implementation("androidx.compose.material:material-icons-extended")
 implementation("androidx.lifecycle:lifecycle-runtime-ktx:2.8.7")
 implementation("androidx.work:work-runtime-ktx:2.10.0")
 implementation("androidx.core:core-ktx:1.15.0")
 implementation("com.squareup.okhttp3:okhttp:4.12.0")
 testImplementation("junit:junit:4.13.2")
 testImplementation("org.json:json:20240303")
 testImplementation("com.squareup.okhttp3:mockwebserver:4.12.0")
}
