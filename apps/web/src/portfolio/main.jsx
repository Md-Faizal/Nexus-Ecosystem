import { StrictMode, useEffect, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { lazy, Suspense } from 'react'
import { LazyMotion, domAnimation } from 'framer-motion'
import gsap from 'gsap'
import { ScrollTrigger } from 'gsap/ScrollTrigger'
import Lenis from 'lenis'
import './index.css'
import App from './App.jsx'
import Loader from './components/Loader/Loader.jsx'

const AccountCenter = lazy(() => import('../account/AccountCenter.jsx'))
const isAccountRoute = window.location.pathname.replace(/\/+$/, '') === '/account'

// Register GSAP plugins
gsap.registerPlugin(ScrollTrigger)

function Root() {
  const [accountIntroDone, setAccountIntroDone] = useState(false)

  useEffect(() => {
    if (isAccountRoute) {
      document.title = 'Nexus Account'
      const shell = document.getElementById('app-shell-preloader')
      if (shell) shell.remove()
      return undefined
    }

    // 1. Initialize Lenis smooth scroll
    const lenis = new Lenis({
      duration: 1.2,
      easing: (t) => Math.min(1, 1.001 - Math.pow(2, -10 * t)),
      smoothWheel: true,
      smoothTouch: false
    })

    // Expose lenis globally for dev / debugging if needed
    window.lenis = lenis

    // 2. Synchronize Lenis scroll with GSAP ScrollTrigger
    lenis.on('scroll', ScrollTrigger.update)

    // 3. Drive Lenis via GSAP ticker for frame-perfect sync
    const updateTicker = (time) => {
      lenis.raf(time * 1000)
    }

    gsap.ticker.add(updateTicker)
    gsap.ticker.lagSmoothing(0)

    return () => {
      gsap.ticker.remove(updateTicker)
      lenis.destroy()
    }
  }, [])

  if (isAccountRoute) {
    return (
      <LazyMotion features={domAnimation}>
        {accountIntroDone && (
          <Suspense fallback={<main className="nexus-account"><div className="account-loading">Loading Nexus Account…</div></main>}>
            <AccountCenter />
          </Suspense>
        )}
        {!accountIntroDone && <Loader onComplete={() => setAccountIntroDone(true)} waitForHome={false} />}
      </LazyMotion>
    )
  }

  return (
    <StrictMode>
      <App />
    </StrictMode>
  )
}

createRoot(document.getElementById('root')).render(<Root />)
