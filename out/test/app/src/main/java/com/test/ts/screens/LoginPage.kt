package com.test.ts.screens

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.test.ts.R
import com.google.firebase.auth.FirebaseAuth

@Composable
fun LoginPage(onNavigate: (String) -> Unit) {
    var isLoginState by remember { mutableStateOf(true) }
    var email by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var error by remember { mutableStateOf("") }
    var loadingState by remember { mutableStateOf(false) }
    var emailInput by remember { mutableStateOf("") }
    var passwordInput by remember { mutableStateOf("") }
    var authError by remember { mutableStateOf(null as String?) }
    Column(modifier = Modifier.fillMaxSize().background(Color(0xFFFFC400)).padding(20.dp)) {
        // Fallback container for <form>
        Column(modifier = Modifier) {
            Text(text = if (isLoginState) "Welcome Back" else "Create Account", modifier = Modifier.clickable { isLoginState = !isLoginState; authError = null }, color = Color(0xFFFFFFFF), fontSize = 28.sp, fontWeight = FontWeight.Bold)
            Text(text = if (isLoginState) "Login to Nexus Live" else "Join Nexus Live", modifier = Modifier.clickable { isLoginState = !isLoginState; authError = null }, color = Color(0xFFFFFFFF), fontSize = 14.sp)
            Text(text = "Email", modifier = Modifier, color = Color(0xFFFFFFFF), fontSize = 13.sp, fontWeight = FontWeight.Bold)
            OutlinedTextField(
                value = emailInput,
                onValueChange = { emailInput = it; authError = null },
                placeholder = { Text("you@email.com") },
                singleLine = true,
                colors = OutlinedTextFieldDefaults.colors(focusedTextColor = Color(0xFF000000), unfocusedTextColor = Color(0xFF000000)),
                modifier = Modifier.fillMaxWidth().background(Color(0xFFFFFFFF), RoundedCornerShape(12.dp))
            )
            Text(text = "Password", modifier = Modifier, color = Color(0xFFFFFFFF), fontSize = 13.sp, fontWeight = FontWeight.Bold)
            OutlinedTextField(
                value = passwordInput,
                onValueChange = { passwordInput = it; authError = null },
                placeholder = { Text("••••••••") },
                singleLine = true,
                visualTransformation = PasswordVisualTransformation(),
                colors = OutlinedTextFieldDefaults.colors(focusedTextColor = Color(0xFF000000), unfocusedTextColor = Color(0xFF000000)),
                modifier = Modifier.fillMaxWidth().background(Color(0xFFFFFFFF), RoundedCornerShape(12.dp))
            )
            Text(text = error, modifier = Modifier, color = Color(0xFFFF6B6B), fontSize = 13.sp)
            Button(onClick = { if (emailInput.isNotBlank() && passwordInput.isNotBlank()) { loadingState = true; authError = null; val auth = FirebaseAuth.getInstance(); if (isLoginState) { auth.signInWithEmailAndPassword(emailInput.trim(), passwordInput).addOnCompleteListener { task -> loadingState = false; if (!task.isSuccessful) authError = task.exception?.localizedMessage ?: "Authentication failed" } } else { auth.createUserWithEmailAndPassword(emailInput.trim(), passwordInput).addOnCompleteListener { task -> loadingState = false; if (!task.isSuccessful) authError = task.exception?.localizedMessage ?: "Sign up failed" } } } }, modifier = Modifier.background(Color(0xFFFFC400)).clip(RoundedCornerShape(12.dp)).padding(14.dp), colors = ButtonDefaults.buttonColors(containerColor = Color(0xFFFFC400), contentColor = Color(0xFF000000))) {
                Text(text = if (loadingState) "Please wait..." else if (isLoginState) "LOGIN" else "SIGN UP")
            }
            Text(text = if (isLoginState) "No account? Sign Up" else "Already have account? Login", modifier = Modifier.clickable { isLoginState = !isLoginState; authError = null }, color = Color(0xFFFFFFFF), fontSize = 14.sp)
        }
    }
    authError?.let { errMsg -> Text(text = errMsg, color = Color(0xFFFF6B6B), modifier = Modifier.padding(top = 8.dp)) }
}
