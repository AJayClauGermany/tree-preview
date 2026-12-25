{-# LANGUAGE GADTs #-}
-- | Shapes and such.
module Data.Shape (Shape (..), area) where

import qualified Data.Map as M

-- | A shape.
data Shape a
  = Circle { radius :: Double }
  | Square Double
  deriving (Show, Eq)

newtype Wrapper = Wrapper { unwrap :: Int }

type Name = String

class HasArea a where
  area :: a -> Double
  unit :: a

instance HasArea (Shape a) where
  area (Circle r) = pi * r * r
  area (Square s) = s * s

-- | Adds up.
total :: [Double] -> Double
total [] = 0
total (x : xs) = x + total xs

helper x = x + 1

limit = 10
