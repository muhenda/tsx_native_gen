"use client";

import { useState } from "react";
import { auth } from "../lib/firebase";
import { signInWithEmailAndPassword, createUserWithEmailAndPassword } from "firebase/auth";

export default function LoginPage() {
  const [isLogin, setIsLogin] = useState(true);
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(false);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError("");
    setLoading(true);
    try {
      if (isLogin) {
        await signInWithEmailAndPassword(auth, email, password);
      } else {
        await createUserWithEmailAndPassword(auth, email, password);
      }
      alert(isLogin ? "Welcome back!" : "Account created!");
    } catch (err: any) {
      setError(err.message);
    }
    setLoading(false);
  };

  return (
    <div style={{
      minHeight: "100vh",
      backgroundColor: "#FFC400", // YELLOW BACKGROUND
      display: "flex",
      justifyContent: "center",
      alignItems: "center",
      padding: 20,
      fontFamily: "sans-serif"
    }}>
      <form onSubmit={handleSubmit} style={{
        width: "100%",
        maxWidth: 400,
        backgroundColor: "#111111", // BLACK CARD ON YELLOW = inputs pop
        borderRadius: 20,
        padding: 24,
        display: "flex",
        flexDirection: "column",
        gap: 14,
      }}>
        <h1 style={{ color: "#FFFFFF", fontSize: 28, fontWeight: "bold", margin: 0, textAlign: "center" }}>
          {isLogin ? "Welcome Back" : "Create Account"}
        </h1>
        <p style={{ color: "#FFFFFF", opacity: 0.8, fontSize: 14, textAlign: "center", margin: 0 }}>
          {isLogin ? "Login to Nexus Live" : "Join Nexus Live"}
        </p>

        <label style={{ color: "#FFFFFF", fontSize: 13, fontWeight: "bold" }}>Email</label>
        <input
          type="email"
          value={email}
          onChange={(e) => setEmail(e.target.value)}
          placeholder="you@email.com"
          required
          style={{
            width: "100%",
            backgroundColor: "#FFFFFF", // WHITE INPUT = YOU CAN SEE IT
            color: "#000000",
            borderRadius: 12,
            padding: 14,
            fontSize: 15,
            border: "2px solid #FFC400",
            outline: "none",
            boxSizing: "border-box"
          }}
        />

        <label style={{ color: "#FFFFFF", fontSize: 13, fontWeight: "bold" }}>Password</label>
        <input
          type="password"
          value={password}
          onChange={(e) => setPassword(e.target.value)}
          placeholder="••••••••"
          required
          style={{
            width: "100%",
            backgroundColor: "#FFFFFF",
            color: "#000000",
            borderRadius: 12,
            padding: 14,
            fontSize: 15,
            border: "2px solid #FFC400",
            outline: "none",
            boxSizing: "border-box"
          }}
        />

        {error && <p style={{ color: "#FF6B6B", fontSize: 13 }}>{error}</p>}

        <button type="submit" disabled={loading} style={{
          backgroundColor: "#FFC400",
          color: "#000000",
          fontWeight: "bold",
          fontSize: 16,
          padding: 14,
          borderRadius: 12,
          border: "none",
          cursor: "pointer",
          marginTop: 6
        }}>
          {loading ? "Please wait..." : isLogin ? "LOGIN" : "SIGN UP"}
        </button>

        <p onClick={() => setIsLogin(!isLogin)} style={{
          color: "#FFFFFF", textAlign: "center", fontSize: 14, cursor: "pointer", textDecoration: "underline"
        }}>
          {isLogin ? "No account? Sign Up" : "Already have account? Login"}
        </p>
      </form>
    </div>
  );
}