plugins {
id("com.android.application")
id("org.jetbrains.kotlin.plugin.compose")
    id("com.google.gms.google-services")
}

android {
namespace = "com.test.ts"
compileSdk { version = release(37) { minorApiLevel = 0 } }

defaultConfig {
applicationId = "com.test.ts"
minSdk = 24
targetSdk = 36
versionCode = 1
versionName = "1.0"
}

    buildTypes {
release {
isMinifyEnabled = true
isShrinkResources = true
            proguardFiles(
getDefaultProguardFile("proguard-android-optimize.txt"),
"proguard-rules.pro"
)
}
}

lint { checkReleaseBuilds = false }
compileOptions {
sourceCompatibility = JavaVersion.VERSION_17
targetCompatibility = JavaVersion.VERSION_17
}
buildFeatures {
compose = true
}
}

kotlin {
compilerOptions {
jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17)
}
}

dependencies {
implementation("androidx.activity:activity-compose:1.13.0")
implementation(platform("androidx.compose:compose-bom:2026.12.00"))
implementation("androidx.compose.ui:ui")
implementation("androidx.compose.material3:material3")

    implementation(platform("com.google.firebase:firebase-bom:35.3.0"))
    implementation("com.google.firebase:firebase-auth")
}
