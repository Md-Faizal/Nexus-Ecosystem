import { useRef } from 'react';
import { AnimatePresence, motion, useReducedMotion } from 'framer-motion';
import '../nexus-auth.css';

const FRAME_PATH = 'M 23 1 H 217 L 239 23 V 107 L 217 129 H 23 L 1 107 V 23 Z';

interface NexusAuthLoaderProps {
  mode?: 'loading' | 'complete';
  onComplete?: () => void;
}

export function NexusAuthLoader({ mode = 'loading', onComplete }: NexusAuthLoaderProps) {
  const completed = useRef(false);
  const reduceMotion = useReducedMotion();
  const isComplete = mode === 'complete';
  const duration = reduceMotion ? 0.01 : isComplete ? 0.9 : 0.7;

  return (
    <AnimatePresence>
      <motion.div
        className="nexus-auth-loader"
        initial={{ opacity: 0 }}
        animate={{ opacity: isComplete ? 0 : 1 }}
        exit={{ opacity: 0 }}
        transition={{
          duration: reduceMotion ? 0.01 : isComplete ? 0.9 : 0.18,
          ease: [0.72, 0, 0.28, 1],
        }}
        role="status"
        aria-label={isComplete ? 'Sign-in complete' : 'Loading'}
      >
        <motion.div
          className="nexus-auth-loader-mark"
          initial={{ scale: 1, opacity: 1 }}
          animate={
            reduceMotion
              ? { scale: 1, opacity: isComplete ? 0 : 1 }
              : isComplete
              ? { scale: [1, 1.08, 24], opacity: [1, 1, 0] }
              : { scale: [0.96, 1], opacity: 1 }
          }
          transition={
            isComplete
              ? {
                  duration,
                  times: reduceMotion ? undefined : [0, 0.16, 1],
                  ease: [0.72, 0, 0.28, 1],
                }
              : {
                  duration,
                  repeat: reduceMotion ? 0 : Infinity,
                  repeatType: 'reverse',
                  ease: 'easeInOut',
                }
          }
          onAnimationComplete={() => {
            if (isComplete && !completed.current) {
              completed.current = true;
              onComplete?.();
            }
          }}
        >
          <svg className="nexus-auth-loader-frame" viewBox="0 0 240 130" aria-hidden="true">
            <motion.path
              d={FRAME_PATH}
              pathLength="1"
              fill="none"
              stroke="currentColor"
              strokeWidth="1.5"
              strokeLinecap="round"
              initial={{ pathLength: 0, opacity: 0.55 }}
              animate={
                reduceMotion
                  ? { pathLength: 1, opacity: 1 }
                  : isComplete
                  ? { pathLength: 1, opacity: 1 }
                  : { pathLength: [0, 1], opacity: [0.45, 1] }
              }
              transition={
                isComplete
                  ? { duration: reduceMotion ? 0.01 : 0.24, ease: 'easeOut' }
                  : { duration: reduceMotion ? 0.01 : 1.2, repeat: reduceMotion ? 0 : Infinity, ease: 'linear' }
              }
            />
          </svg>
          <img src="/favicon.svg?v=fz" alt="FZ" />
        </motion.div>
      </motion.div>
    </AnimatePresence>
  );
}
